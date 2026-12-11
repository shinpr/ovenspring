import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, fn, spyOn, userEvent, waitFor, within } from 'storybook/test'
import { ApiError } from '../../api/client.ts'
import type { Config, Settings, SlackConfig, Way } from '../../api/types.gen.ts'
import { NONE_CHOSEN } from '../../components/WaysChoice/WaysChoice.tsx'
import { settings, skills } from '../../fixtures/settings.ts'
import { SettingsView } from './SettingsView.tsx'
import type { Save } from './sections.tsx'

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

function withPersonReviews(kinds: Config['person_reviews']): Settings {
  return { ...settings, config: { ...settings.config, person_reviews: kinds } }
}

/** Golden state 7: Agents, with the reviewer's form open on Codex; one form opens at a time. */
export const Agents: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('button', { name: 'Change Reviewer' }))
    const reviewer = canvas.getByRole('form', { name: 'Reviewer' })
    await expect(within(reviewer).getByRole('radio', { name: 'Codex' })).toBeChecked()
    await expect(within(reviewer).getByRole('combobox', { name: 'Effort' })).toHaveValue('high')
    await userEvent.click(canvas.getByRole('button', { name: 'Change Lead' }))
    await expect(canvas.queryByRole('form', { name: 'Reviewer' })).toBeNull()
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(args.save).toHaveBeenCalledWith('roles', {
      role: 'lead',
      cli: 'claude',
      model: 'claude-opus-5-5',
      effort: 'high',
      skills: [],
      append: '',
    })
  },
}

/** Merging: what is always held is fixed; each category held by path is its own row. */
export const Merging: Story = {
  args: { section: 'merging' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.queryByRole('button', { name: 'Change Always held for you' })).toBeNull()
    await userEvent.click(canvas.getByRole('button', { name: 'Change CI changes' }))
    await userEvent.type(
      canvas.getByRole('textbox', { name: 'Path patterns, one per line' }),
      '.github/**'
    )
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(args.save).toHaveBeenCalledWith('general', {
      baseBranch: 'main',
      mergeBy: 'factory',
      held: { schema: ['db/migrations/**'], ci: ['.github/**'] },
      personReviews: { payments: 'How customers are charged or refunded' },
      agreementsPath: '.ovenspring/agreements',
      knowledgePath: '.ovenspring/knowledge',
      agreementsInRepository: true,
      githubToken: null,
    })
  },
}

/** Agents: the working agreements and knowledge folders follow the repository's own layout. */
export const Folders: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    for (const [name, saved, entered, change] of [
      [
        'Working agreements folder',
        '.ovenspring/agreements',
        'docs/factory/agreements',
        { agreementsPath: 'docs/factory/agreements' },
      ],
      [
        'Knowledge folder',
        '.ovenspring/knowledge',
        'docs/knowledge',
        { knowledgePath: 'docs/knowledge' },
      ],
    ] as const) {
      await expect(canvas.getByText(saved)).toBeVisible()
      await userEvent.click(canvas.getByRole('button', { name: `Change ${name}` }))
      const folder = canvas.getByRole('textbox', { name: 'Folder in the repository' })
      await userEvent.clear(folder)
      await userEvent.type(folder, entered)
      await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
      await expect(args.save).toHaveBeenCalledWith('general', expect.objectContaining(change))
    }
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

/** Agents, kept only on this machine: no folder rows, and a save keeps the choice and the folders. */
export const KeptOnThisMachineSaved: Story = {
  args: { settings: keptOnThisMachine() },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('Only on this machine', { selector: 'b' })).toBeVisible()
    await expect(
      canvas.queryByRole('button', { name: 'Change Working agreements folder' })
    ).toBeNull()
    await expect(canvas.queryByRole('button', { name: 'Change Knowledge folder' })).toBeNull()
    await userEvent.click(
      canvas.getByRole('button', {
        name: 'Change Where the working agreements and knowledge are kept',
      })
    )
    await expect(canvas.getByRole('radio', { name: /Only on this machine/ })).toBeChecked()
    await userEvent.click(canvas.getByRole('radio', { name: /In the repository/ }))
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(args.save).toHaveBeenCalledWith(
      'general',
      expect.objectContaining({
        agreementsPath: '.ovenspring/agreements',
        knowledgePath: '.ovenspring/knowledge',
        agreementsInRepository: true,
      })
    )
  },
}

/**
 * Changes a person reviews: the owner adds a kind in its own fields. The saved kinds stay as they
 * were, with a colon in a name and a line break in a description.
 */
export const PersonReviews: Story = {
  args: {
    section: 'merging',
    settings: withPersonReviews({
      payments: 'How customers are charged or refunded',
      'api: public': 'Anything other teams call',
      storage: 'How orders are stored\nHow long they are kept',
    }),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    for (const [name, line] of [
      ['payments', 'payments: How customers are charged or refunded'],
      ['api: public', 'api: public: Anything other teams call'],
      ['storage', 'storage: How orders are stored How long they are kept'],
    ] as const) {
      const bold = canvas.getByText(name, { selector: 'b' })
      await expect(bold).toBeVisible()
      await expect(bold.parentElement).toHaveTextContent(line)
    }
    await userEvent.click(canvas.getByRole('button', { name: 'Change Changes a person reviews' }))
    const names = canvas.getAllByRole('textbox', { name: 'Name' })
    await expect(names[0]).toHaveFocus()
    await expect(names.map((el) => (el instanceof HTMLInputElement ? el.value : null))).toEqual([
      'payments',
      'api: public',
      'storage',
    ])
    const descriptions = canvas.getAllByRole('textbox', { name: 'Description' })
    await expect(
      descriptions.map((el) => (el instanceof HTMLTextAreaElement ? el.value : null))
    ).toEqual([
      'How customers are charged or refunded',
      'Anything other teams call',
      'How orders are stored\nHow long they are kept',
    ])
    await userEvent.click(canvas.getByRole('button', { name: 'Add a kind of change' }))
    const added = within(canvas.getByRole('group', { name: 'Kind 4' }))
    await userEvent.type(added.getByRole('textbox', { name: 'Name' }), 'auth')
    await userEvent.type(
      added.getByRole('textbox', { name: 'Description' }),
      'sign-in, sessions and who may see what'
    )
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(args.save).toHaveBeenCalledOnce()
    await expect(args.save).toHaveBeenCalledWith('general', {
      baseBranch: 'main',
      mergeBy: 'factory',
      held: { schema: ['db/migrations/**'] },
      personReviews: {
        payments: 'How customers are charged or refunded',
        'api: public': 'Anything other teams call',
        storage: 'How orders are stored\nHow long they are kept',
        auth: 'sign-in, sessions and who may see what',
      },
      agreementsPath: '.ovenspring/agreements',
      knowledgePath: '.ovenspring/knowledge',
      agreementsInRepository: true,
      githubToken: null,
    })
  },
}

/**
 * With none saved, the form opens on a blank kind. Focus follows Add and Remove, and Enter in a
 * Name saves, leaving out the kind left blank.
 */
export const PersonReviewsFirst: Story = {
  args: { section: 'merging', settings: withPersonReviews({}) },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const kind = (n: number) => within(canvas.getByRole('group', { name: `Kind ${n}` }))
    const nameOf = (n: number) => kind(n).getByRole('textbox', { name: 'Name' })
    const add = () => canvas.getByRole('button', { name: 'Add a kind of change' })

    await userEvent.click(canvas.getByRole('button', { name: 'Change Changes a person reviews' }))
    await expect(nameOf(1)).toHaveFocus()
    await userEvent.click(canvas.getByRole('button', { name: 'Remove kind 1' }))
    await expect(canvas.queryByRole('group')).toBeNull()
    await expect(add()).toHaveFocus()
    await userEvent.click(add())
    await expect(nameOf(1)).toHaveFocus()
    await userEvent.click(add())
    await expect(nameOf(2)).toHaveFocus()

    await userEvent.type(
      kind(1).getByRole('textbox', { name: 'Description' }),
      'How customers are charged'
    )
    await userEvent.type(nameOf(1), 'payments{Enter}')
    await expect(args.save).toHaveBeenCalledOnce()
    await expect(args.save).toHaveBeenCalledWith(
      'general',
      expect.objectContaining({ personReviews: { payments: 'How customers are charged' } })
    )
  },
}

/** Each removal renumbers the kinds left and moves focus; saving with none left saves no kinds. */
export const PersonReviewsRemoved: Story = {
  args: {
    section: 'merging',
    settings: withPersonReviews({
      auth: 'How people sign in',
      payments: 'How customers are charged',
      storage: 'How orders are stored',
    }),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const expectKinds = async (names: readonly string[]): Promise<void> => {
      await expect(canvas.queryAllByRole('group')).toHaveLength(names.length)
      for (const [index, name] of names.entries()) {
        const kind = within(canvas.getByRole('group', { name: `Kind ${index + 1}` }))
        await expect(kind.getByRole('textbox', { name: 'Name' })).toHaveValue(name)
        await expect(kind.getByRole('button', { name: `Remove kind ${index + 1}` })).toBeVisible()
      }
    }
    await userEvent.click(canvas.getByRole('button', { name: 'Change Changes a person reviews' }))

    await userEvent.click(canvas.getByRole('button', { name: 'Remove kind 2' }))
    await expectKinds(['auth', 'storage'])
    await expect(canvas.getByDisplayValue('storage')).toHaveFocus()

    await userEvent.click(canvas.getByRole('button', { name: 'Remove kind 2' }))
    await expectKinds(['auth'])
    await expect(canvas.getByDisplayValue('auth')).toHaveFocus()

    await userEvent.click(canvas.getByRole('button', { name: 'Remove kind 1' }))
    await expectKinds([])
    await expect(canvas.getByRole('button', { name: 'Add a kind of change' })).toHaveFocus()

    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(args.save).toHaveBeenCalledOnce()
    await expect(args.save).toHaveBeenCalledWith(
      'general',
      expect.objectContaining({ personReviews: {} })
    )
  },
}

/**
 * Golden state 17: each missing part is named under its own field. Focus goes to the first invalid
 * field on each refused save, and otherwise stays where the owner types.
 */
export const PersonReviewsMissingParts: Story = {
  args: { section: 'merging', settings: withPersonReviews({}) },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('button', { name: 'Change Changes a person reviews' }))
    await userEvent.type(canvas.getByRole('textbox', { name: 'Name' }), 'payments')
    await userEvent.click(canvas.getByRole('button', { name: 'Add a kind of change' }))
    const first = within(canvas.getByRole('group', { name: 'Kind 1' }))
    const second = within(canvas.getByRole('group', { name: 'Kind 2' }))
    const description = first.getByRole('textbox', { name: 'Description' })
    const name = second.getByRole('textbox', { name: 'Name' })
    await userEvent.type(
      second.getByRole('textbox', { name: 'Description' }),
      'How people sign in, and how long they stay signed in'
    )
    const expectBothRefused = async (): Promise<void> => {
      await expect(
        first.getByText('The description is missing. Describe which changes this kind covers.')
      ).toBeVisible()
      await expect(
        second.getByText('The name is missing. Enter a name for this kind of change.')
      ).toBeVisible()
      await expect(description).toBeInvalid()
      await expect(description).toHaveAccessibleDescription(
        'The changes it covers, such as how customers are charged or refunded. The description is missing. Describe which changes this kind covers.'
      )
      await expect(name).toBeInvalid()
      await expect(name).toHaveAccessibleDescription(
        'A short name, such as payments. The name is missing. Enter a name for this kind of change.'
      )
    }

    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(description).toHaveFocus())
    await expectBothRefused()

    // The name is focused once: typing into it must not depend on focusing it again.
    await userEvent.click(name)
    await userEvent.keyboard('sign-in')
    await expect(name).toHaveFocus()
    await expect(name).toHaveValue('sign-in')
    await expect(description).toHaveValue('')
    await expectBothRefused()

    await userEvent.clear(name)
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(description).toHaveFocus())
    await expectBothRefused()
    await expect(args.save).not.toHaveBeenCalled()
  },
}

/**
 * Every refusal shows at once, each with its own kind as kinds are removed and added. A refusal
 * from the server shows under the buttons, and the form keeps what was entered.
 */
export const PersonReviewsRefusals: Story = {
  args: {
    section: 'merging',
    settings: withPersonReviews({}),
    save: fn<Save>(async () => ({ person_reviews: 'These kinds cannot be saved.' })),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const kind = (n: number) => within(canvas.getByRole('group', { name: `Kind ${n}` }))
    const nameOf = (n: number) => kind(n).getByRole('textbox', { name: 'Name' })
    const descriptionOf = (n: number) => kind(n).getByRole('textbox', { name: 'Description' })
    const add = () => canvas.getByRole('button', { name: 'Add a kind of change' })
    const nameHint = 'A short name, such as payments.'
    const descriptionHint = 'The changes it covers, such as how customers are charged or refunded.'
    const missingDescription =
      'The description is missing. Describe which changes this kind covers.'

    await userEvent.click(canvas.getByRole('button', { name: 'Change Changes a person reviews' }))
    const entered = [
      ['   ', 'How people sign in'],
      ['refunds', ''],
      ['Refunds', 'How refunds are shown'],
      ['refunds ', 'How refunds are paid'],
    ] as const
    for (const [index, [name, description]] of entered.entries()) {
      if (index > 0) {
        await userEvent.click(add())
      }
      await userEvent.type(nameOf(index + 1), name)
      if (description !== '') {
        await userEvent.type(descriptionOf(index + 1), description)
      }
    }
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))

    await waitFor(() => expect(nameOf(1)).toBeInvalid())
    for (const [n, name, description] of [
      [1, 'The name is missing. Enter a name for this kind of change.', ''],
      [2, '', missingDescription],
      [3, '', ''],
      [4, 'Another kind already has this name. Enter a different name.', ''],
    ] as const) {
      await expect(nameOf(n)).toHaveAccessibleDescription(`${nameHint} ${name}`.trim())
      await expect(descriptionOf(n)).toHaveAccessibleDescription(
        `${descriptionHint} ${description}`.trim()
      )
    }
    await expect(args.save).not.toHaveBeenCalled()

    await userEvent.click(canvas.getByRole('button', { name: 'Remove kind 1' }))
    await userEvent.click(canvas.getByRole('button', { name: 'Remove kind 3' }))
    await userEvent.click(add())
    for (const [n, value, name, description] of [
      [1, 'refunds', '', missingDescription],
      [2, 'Refunds', '', ''],
      [3, '', '', ''],
    ] as const) {
      await expect(nameOf(n)).toHaveValue(value)
      await expect(nameOf(n)).toHaveAccessibleDescription(`${nameHint} ${name}`.trim())
      await expect(descriptionOf(n)).toHaveAccessibleDescription(
        `${descriptionHint} ${description}`.trim()
      )
    }
    await expect(canvas.queryByRole('alert')).toBeNull()

    await userEvent.type(descriptionOf(1), 'How refunds are paid')
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))

    await expect(await canvas.findByRole('alert')).toHaveTextContent('These kinds cannot be saved.')
    await expect(args.save).toHaveBeenCalledOnce()
    await expect(args.save).toHaveBeenCalledWith(
      'general',
      expect.objectContaining({
        personReviews: {
          refunds: 'How refunds are paid',
          Refunds: 'How refunds are shown',
        },
      })
    )
    await expect(canvas.getAllByRole('group')).toHaveLength(3)
    for (const [n, name, description] of [
      [1, 'refunds', 'How refunds are paid'],
      [2, 'Refunds', 'How refunds are shown'],
      [3, '', ''],
    ] as const) {
      await expect(nameOf(n)).toHaveValue(name)
      await expect(nameOf(n)).toBeValid()
      await expect(descriptionOf(n)).toHaveValue(description)
      await expect(descriptionOf(n)).toBeValid()
    }
  },
}

/** Golden state 16: the form open on two saved kinds. */
export const PersonReviewsOpen: Story = {
  args: {
    section: 'merging',
    settings: withPersonReviews({
      payments: 'How customers are charged or refunded',
      'sign-in': 'How people sign in, and how long they stay signed in',
    }),
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('button', { name: 'Change Changes a person reviews' }))
    for (const [title, name, description] of [
      ['Kind 1', 'payments', 'How customers are charged or refunded'],
      ['Kind 2', 'sign-in', 'How people sign in, and how long they stay signed in'],
    ] as const) {
      const kind = within(canvas.getByRole('group', { name: title }))
      await expect(kind.getByRole('textbox', { name: 'Name' })).toHaveValue(name)
      await expect(kind.getByRole('textbox', { name: 'Description' })).toHaveValue(description)
    }
  },
}

/** Safety: the commands always denied are said before the owner's own. */
export const Safety: Story = {
  args: { section: 'safety' },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/^Always denied:/)).toHaveTextContent(
      "Always denied: git push, git commit, gh pr merge, approving a pull request, and GitHub's merge and review endpoints."
    )
    await expect(canvas.getByText(/^Review rounds:/)).toHaveTextContent('Review rounds: no limit')
    await expect(canvas.getByText(/^CI fixes:/)).toHaveTextContent('CI fixes: no limit')
  },
}

/** Escalation: off until set; 0 is refused with the reason under the field, and 3 then saves. */
export const EscalationOff: Story = {
  args: {
    section: 'safety',
    save: fn<Save>(async (_section, body) =>
      typeof body === 'object' && body !== null && 'escalation' in body && body.escalation === 0
        ? { 'limits.escalation': 'Enter 1 or more, or leave it empty to turn it off.' }
        : {}
    ),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('off')).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Change Escalation' }))
    const field = canvas.getByRole('textbox', { name: 'Escalation' })
    await userEvent.type(field, '0')
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(
      await canvas.findByText('Enter 1 or more, or leave it empty to turn it off.')
    ).toBeVisible()
    await expect(field).toHaveAccessibleDescription(
      '1 or more. Empty to turn it off. Enter 1 or more, or leave it empty to turn it off.'
    )
    await expect(field).toHaveFocus()
    await userEvent.clear(field)
    await userEvent.type(field, '3')
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(args.save).toHaveBeenLastCalledWith('limits', {
      issues_at_once: 3,
      escalation: 3,
    })
    await waitFor(() => expect(canvas.queryByRole('form', { name: 'Escalation' })).toBeNull())
  },
}

/** Escalation, when set: emptying it turns it off and keeps the other limits. */
export const EscalationSet: Story = {
  args: {
    section: 'safety',
    settings: {
      ...settings,
      config: {
        ...settings.config,
        limits: { issues_at_once: 2, review_rounds: 4, fix_ci_rounds: 5, escalation: 7 },
      },
    },
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('7')).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Change Escalation' }))
    const field = canvas.getByRole('textbox', { name: 'Escalation' })
    await expect(field).toHaveValue('7')
    await userEvent.clear(field)
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(args.save).toHaveBeenCalledWith('limits', {
      issues_at_once: 2,
      review_rounds: 4,
      fix_ci_rounds: 5,
      escalation: null,
    })
    await waitFor(() => expect(canvas.queryByRole('form', { name: 'Escalation' })).toBeNull())
  },
}

/** Running the product: the same choice as setup; a change that does not start shows its output. */
export const Product: Story = {
  args: {
    section: 'product',
    save: fn(async () => ({
      check: 'the app exited before it was ready; its log ends with:\nmissing script: dev',
    })),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('pnpm dev --port $PORT')).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Change Commands' }))
    const start = canvas.getByRole('textbox', { name: 'Start' })
    await userEvent.clear(start)
    await userEvent.type(start, 'pnpm start')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenCalledWith('app', {
      runs: 'commands',
      setup: 'pnpm install',
      start: 'pnpm start',
      ready: null,
    })
    await expect(await canvas.findByText(/missing script: dev/)).toBeVisible()
    await userEvent.click(canvas.getByRole('radio', { name: /There is nothing to run/ }))
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenLastCalledWith('app', { runs: 'nothing' })
  },
}

/**
 * Connections: GitHub names the repository and the account it acts as; a saved key is named by how
 * it ends, kept unless replaced, and replaced on request.
 */
export const SavedKey: Story = {
  args: { section: 'connections' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/^Repository/)).toHaveTextContent(
      "Repository acme/storefront (this folder's origin)"
    )
    await expect(canvas.getByText(/^Acting as/)).toHaveTextContent(
      'Acting as acme-factory-bot, with the signed-in gh'
    )
    await userEvent.click(canvas.getByRole('button', { name: 'Change Issue tracker' }))
    const form = within(canvas.getByRole('form', { name: 'Issue tracker' }))
    await expect(form.getByText(/Saved, ending in fj39\./)).toBeVisible()
    await userEvent.click(form.getByRole('button', { name: 'Replace API key' }))
    await expect(form.getByLabelText('API key')).toHaveFocus()
    await userEvent.type(form.getByLabelText('API key'), 'lin_api_typo')
    await userEvent.click(form.getByRole('button', { name: 'Keep the saved one' }))
    await expect(form.getByRole('button', { name: 'Replace API key' })).toHaveFocus()
    await userEvent.click(form.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenLastCalledWith('tracker', {
      kind: 'linear',
      team: 'ACME',
      filter: '',
      depth: 1,
      apiKey: null,
    })

    await userEvent.click(canvas.getByRole('button', { name: 'Change Issue tracker' }))
    const reopened = within(canvas.getByRole('form', { name: 'Issue tracker' }))
    await userEvent.click(reopened.getByRole('button', { name: 'Replace API key' }))
    await userEvent.type(reopened.getByLabelText('API key'), 'lin_api_new0001')
    await userEvent.type(reopened.getByLabelText('Filter command'), './.ovenspring/filter-issue.sh')
    await userEvent.click(reopened.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenLastCalledWith('tracker', {
      kind: 'linear',
      team: 'ACME',
      filter: './.ovenspring/filter-issue.sh',
      depth: 1,
      apiKey: 'lin_api_new0001',
    })
  },
}

/**
 * Connections, sub-issue depth: the summary states the tree rule; a fraction or a number above
 * 4294967295 is refused at the field before saving, the server's refusal of 0 reaches the field, and a valid
 * depth is saved with the row.
 */
export const SubIssueDepth: Story = {
  args: {
    section: 'connections',
    save: fn<Save>(async (_section, body) =>
      typeof body === 'object' && body !== null && 'depth' in body && body.depth === 0
        ? { 'tracker.depth': 'Enter 1 or more.' }
        : {}
    ),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('Top issues only; their sub-issues are left alone')).toBeVisible()
    await expect(canvas.getByText('No filter command')).toBeVisible()
    await expect(canvas.queryByText('Every open issue reaches the agents')).toBeNull()

    await userEvent.click(canvas.getByRole('button', { name: 'Change Issue tracker' }))
    const field = canvas.getByRole('textbox', { name: 'Sub-issue depth' })
    await expect(field).toHaveValue('1')
    await userEvent.clear(field)
    await userEvent.type(field, '2.0000000000000001')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(field).toHaveAccessibleDescription(
      expect.stringContaining('Enter a whole number from 1 to 4294967295.')
    )
    await expect(args.save).not.toHaveBeenCalled()

    await userEvent.clear(field)
    await userEvent.type(field, '0')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenLastCalledWith(
      'tracker',
      expect.objectContaining({ depth: 0 })
    )
    await waitFor(() =>
      expect(field).toHaveAccessibleDescription(expect.stringContaining('Enter 1 or more.'))
    )

    await userEvent.clear(field)
    await userEvent.type(field, '4294967296')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(field).toHaveAccessibleDescription(
      expect.stringContaining('Enter a whole number from 1 to 4294967295.')
    )
    await expect(args.save).toHaveBeenCalledTimes(1)

    await userEvent.clear(field)
    await userEvent.type(field, '2')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenLastCalledWith('tracker', {
      kind: 'linear',
      team: 'ACME',
      filter: '',
      depth: 2,
      apiKey: null,
    })
    await waitFor(() => expect(canvas.queryByRole('form', { name: 'Issue tracker' })).toBeNull())
  },
}

/** Connections, sub-issue depth 2: the summary names the level sub-issues are taken down to. */
export const SubIssueDepthTwo: Story = {
  args: {
    section: 'connections',
    settings: {
      ...settings,
      config: { ...settings.config, tracker: { ...settings.config.tracker, depth: 2 } },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('Sub-issues taken down to level 2')).toBeVisible()
    await expect(canvas.queryByText('Top issues only; their sub-issues are left alone')).toBeNull()
  },
}

/**
 * Golden state 15: Connections with the Error notices row open; the saved choice has the focus and
 * the arrow keys move it.
 */
export const ErrorNotices: Story = {
  args: { section: 'connections' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByText('A message in Slack when an error starts and when it clears.')
    ).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Change Error notices' }))
    const group = canvas.getByRole('group', { name: 'Error notices' })
    await expect(within(group).getByRole('radio', { name: 'On (default)' })).toHaveFocus()
    await userEvent.keyboard('{ArrowDown}')
    await expect(within(group).getByRole('radio', { name: 'Off' })).toBeChecked()
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(args.save).toHaveBeenCalledWith('notices', { errors: false })
  },
}

function withWays(
  ways: Way[],
  slack: SlackConfig | null = settings.config.slack ?? null
): Settings {
  return { ...settings, config: { ...settings.config, owner: { ways }, slack } }
}

/** The Connections rows' Change buttons, in order. */
const changes = (canvas: ReturnType<typeof within>): Array<string | null> =>
  canvas
    .getAllByRole('button', { name: /^Change / })
    .map((b: HTMLElement) => b.getAttribute('aria-label'))

const SESSION_ANSWERS =
  "In your coding agent session: whoever answers through Oven Spring's MCP server in this repository. It cannot tell who that is, so an approval there is recorded as given through MCP."

/** Golden state 20, Slack only: every row, with Slack's members as the people answered. */
export const ConnectionsSlackOnly: Story = {
  args: { section: 'connections' },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(changes(canvas)).toEqual([
      'Change GitHub',
      'Change Issue tracker',
      'Change How you talk with the factory',
      'Change Slack',
      'Change Error notices',
      'Change Who the factory answers',
    ])
    const ways = canvas.getByRole('button', { name: 'Change How you talk with the factory' })
    const waysRow = within(ways.closest('li') ?? canvasElement)
    await expect(
      waysRow.getByText('Every decision that is yours reaches you in each way you choose.')
    ).toBeVisible()
    await expect(waysRow.getByText('Slack', { selector: 'b' })).toBeVisible()
    await expect(waysRow.queryByText(/Your coding agent session/)).toBeNull()
    await expect(
      canvas.getByText('Where decisions reach you in Slack, and where you talk with the lead.')
    ).toBeVisible()
    await expect(
      canvas.getByText('Only these Slack members can approve, answer and pause in Slack.')
    ).toBeVisible()
    await expect(canvas.getByText(/^In Slack:/)).toHaveTextContent('In Slack: U0123456789')
    await expect(canvas.queryByText(SESSION_ANSWERS)).toBeNull()
  },
}

/**
 * Golden state 20, the session only: Slack is gone; Error notices stays in its place and says what
 * notices do in the session; Who the factory answers names whoever answers in the session, with
 * nothing to change.
 */
export const ConnectionsSessionOnly: Story = {
  args: { section: 'connections', settings: withWays(['session']) },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(changes(canvas)).toEqual([
      'Change GitHub',
      'Change Issue tracker',
      'Change How you talk with the factory',
      'Change Error notices',
    ])
    await expect(canvas.getByText('Your coding agent session')).toBeVisible()
    await expect(canvas.getByText('Who can answer and approve for you.')).toBeVisible()
    await expect(canvas.getByText(SESSION_ANSWERS)).toBeVisible()
    await expect(canvas.queryByText(/^In Slack:/)).toBeNull()
    await expect(
      canvas.getByText('Your coding agent session shows each error while it lasts.')
    ).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Change Error notices' }))
    const group = canvas.getByRole('group', { name: 'Error notices' })
    await expect(
      within(group).getByText('Your coding agent session shows each error while it lasts.')
    ).toBeVisible()
    await expect(
      within(group).getByText(
        'Your coding agent session shows no errors. The Events page still shows every error.'
      )
    ).toBeVisible()
    await expect(canvas.queryByText(/Slack/)).toBeNull()
  },
}

/**
 * Golden state 20, both: one summary line per way and both kinds of people answered. Saving with
 * neither way checked is refused at the choice; taking Slack away saves only the ways.
 */
export const ConnectionsBoth: Story = {
  args: { section: 'connections', settings: withWays(['slack', 'session']) },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/^In Slack:/)).toBeVisible()
    await expect(canvas.getByText(SESSION_ANSWERS)).toBeVisible()
    await expect(
      canvas.getByText('Only these Slack members can approve, answer and pause in Slack.')
    ).toBeVisible()
    await expect(
      canvas.getByText(
        'A message in Slack when an error starts and when it clears. Your coding agent session shows each error while it lasts.'
      )
    ).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Change Error notices' }))
    const notices = within(canvas.getByRole('group', { name: 'Error notices' }))
    await expect(
      notices.getByText(
        'One message when an error starts and one when it clears, however often it repeats in between. Your coding agent session shows each error while it lasts.'
      )
    ).toBeVisible()
    await expect(
      notices.getByText(
        'No messages about errors. Your coding agent session shows no errors. The Events page still shows every error.'
      )
    ).toBeVisible()

    await userEvent.click(
      canvas.getByRole('button', { name: 'Change How you talk with the factory' })
    )
    const slack = canvas.getByRole('checkbox', { name: 'Slack' })
    await expect(slack).toHaveFocus()
    await expect(slack).toBeChecked()
    await userEvent.click(slack)
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Your coding agent session' }))
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(args.save).not.toHaveBeenCalled()
    await expect(
      canvas.getByRole('group', { name: 'How you talk with the factory' })
    ).toHaveAccessibleDescription(expect.stringContaining(NONE_CHOSEN))
    await expect(canvas.getByRole('checkbox', { name: 'Slack' })).toHaveFocus()

    await userEvent.click(canvas.getByRole('checkbox', { name: 'Your coding agent session' }))
    await expect(canvas.getByText('Applies at once.')).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(args.save).toHaveBeenCalledWith('ways', { ways: ['session'], slack: null })
    await waitFor(() =>
      expect(
        canvas.getByRole('button', { name: 'Change How you talk with the factory' })
      ).toHaveFocus()
    )
  },
}

/**
 * Golden state 21, adding Slack with no saved connection: Slack's how-to and four fields, checked
 * as they are entered; Check and save names each empty field, then saves them with both ways.
 */
export const AddSlackNew: Story = {
  args: {
    section: 'connections',
    settings: {
      ...withWays(['session'], null),
      held: settings.held.filter((h) => !h.credential.startsWith('slack-')),
    },
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(
      canvas.getByRole('button', { name: 'Change How you talk with the factory' })
    )
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
    await expect(canvas.getByText('Create the app once:')).toBeVisible()
    await expect(canvas.getByText('Checked before saving. Applies at once.')).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).not.toHaveBeenCalled()
    await expect(canvas.getByLabelText('Bot token')).toHaveFocus()
    for (const [label, why] of [
      ['Bot token', 'Enter the bot token.'],
      ['App-level token', 'Enter the app-level token.'],
      ['Channel ID', 'Enter the channel ID.'],
      ['Your Slack member ID', 'Enter your Slack member ID.'],
    ] as const) {
      await expect(canvas.getByLabelText(label)).toHaveAccessibleDescription(
        expect.stringContaining(why)
      )
    }
    await userEvent.type(canvas.getByLabelText('Bot token'), 'xoxb-0002')
    await userEvent.type(canvas.getByLabelText('App-level token'), 'xapp-0002')
    await userEvent.type(canvas.getByLabelText('Channel ID'), 'C0123456789')
    await userEvent.type(canvas.getByLabelText('Your Slack member ID'), 'U0123456789')
    await userEvent.tab()
    await expect(await canvas.findByText(/Connected to #acme-factory/)).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenCalledWith('ways', {
      ways: ['slack', 'session'],
      slack: {
        place: 'channel',
        channel: 'C0123456789',
        owners: ['U0123456789'],
        botToken: 'xoxb-0002',
        appToken: 'xapp-0002',
      },
    })
  },
}

/**
 * Slack chosen in a file with no Slack details: the ways editor asks for them as when Slack is
 * added with no saved connection, so the owner keeps Slack and enters them there.
 */
export const SlackChosenWithoutDetails: Story = {
  args: {
    section: 'connections',
    settings: { ...withWays(['slack'], null), problem: 'slack.channel: enter the channel ID' },
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(
      canvas.getByRole('button', { name: 'Change How you talk with the factory' })
    )
    await expect(canvas.getByRole('checkbox', { name: 'Slack' })).toBeChecked()
    await userEvent.type(canvas.getByLabelText('Bot token'), 'xoxb-0002')
    await userEvent.type(canvas.getByLabelText('App-level token'), 'xapp-0002')
    await userEvent.type(canvas.getByLabelText('Channel ID'), 'C0123456789')
    await userEvent.type(canvas.getByLabelText('Your Slack member ID'), 'U0123456789')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenCalledWith('ways', {
      ways: ['slack'],
      slack: {
        place: 'channel',
        channel: 'C0123456789',
        owners: ['U0123456789'],
        botToken: 'xoxb-0002',
        appToken: 'xapp-0002',
      },
    })
  },
}

/**
 * Golden state 21, adding Slack back with the connection kept: its saved tokens with Replace, its
 * channel and its members; the check refuses the saved bot token, whose field opens with the
 * reason, the draft kept.
 */
export const AddSlackBackRefusedToken: Story = {
  args: {
    section: 'connections',
    settings: withWays(['session']),
    save: fn<Save>(async () => ({ bot_token: 'Slack refused the bot token (invalid_auth).' })),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(
      canvas.getByRole('button', { name: 'Change How you talk with the factory' })
    )
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
    await expect(
      canvas.getByText(
        'The Slack connection you used before is kept, with its members. It is checked again when you save.'
      )
    ).toBeVisible()
    await expect(canvas.getByRole('button', { name: 'Replace Bot token' })).toBeVisible()
    await expect(canvas.getByText(/Saved, ending in Q7mT\./)).toBeVisible()
    await expect(canvas.getByText(/Saved, ending in c2Vb\./)).toBeVisible()
    await expect(canvas.getByLabelText('Channel ID')).toHaveValue('C0123456789')
    await expect(canvas.getByLabelText('Slack member IDs, one per line')).toHaveValue('U0123456789')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenCalledWith('ways', {
      ways: ['slack', 'session'],
      slack: {
        place: 'channel',
        channel: 'C0123456789',
        owners: ['U0123456789'],
        botToken: null,
        appToken: null,
      },
    })
    const bot = await canvas.findByLabelText('Bot token')
    await expect(bot).toHaveFocus()
    await expect(bot).toHaveAccessibleDescription(
      expect.stringContaining('Slack refused the bot token (invalid_auth).')
    )
    await expect(canvas.getByRole('checkbox', { name: 'Slack' })).toBeChecked()
    await expect(canvas.getByRole('button', { name: 'Check and save' })).toBeVisible()

    // Kept again and refused for the same reason, the field opens again where it is replaced.
    await userEvent.click(canvas.getByRole('button', { name: 'Keep the saved one' }))
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(await canvas.findByLabelText('Bot token')).toHaveFocus()

    // Shown again with the refusal standing, the field is open.
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
    await expect(canvas.getByLabelText('Bot token')).toHaveAttribute('type', 'password')
  },
}

/**
 * Golden state 21, adding Slack back refused because Slack has no saved member: the reason shows
 * under the members field shown with the kept connection, where it is corrected and saved.
 */
export const AddSlackBackNoMember: Story = {
  args: {
    section: 'connections',
    settings: withWays(['session']),
    save: fn<Save>(async (_section, body) =>
      JSON.stringify(body).includes('U0123456789')
        ? { 'slack.owners': 'Slack has no member U0123456789 (user_not_found).' }
        : {}
    ),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(
      canvas.getByRole('button', { name: 'Change How you talk with the factory' })
    )
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    const members = await canvas.findByLabelText('Slack member IDs, one per line')
    await expect(members).toHaveFocus()
    await expect(members).toHaveAccessibleDescription(
      expect.stringContaining('Slack has no member U0123456789 (user_not_found).')
    )
    await userEvent.clear(members)
    await userEvent.type(members, 'U0987654321')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenLastCalledWith('ways', {
      ways: ['slack', 'session'],
      slack: {
        place: 'channel',
        channel: 'C0123456789',
        owners: ['U0987654321'],
        botToken: null,
        appToken: null,
      },
    })
  },
}

const DIRECT: SlackConfig = { place: 'direct-message', channel: null, owners: ['U0123456789'] }
const TWO_MEMBERS: SlackConfig = {
  place: 'channel',
  channel: 'C0123456789',
  owners: ['U0123456789', 'U0222222222'],
}
const NO_MEMBER = 'Slack has no member U0333333333 (user_not_found).'
const CHANNEL_SCOPES =
  "This token still has the app's channel permissions. Slack keeps them until the app is removed: remove the app from your workspace, install it again and enter the new bot token."

/** The row a Change button belongs to. */
const rowOf = (canvas: ReturnType<typeof within>, name: string) =>
  within(canvas.getByRole('button', { name: `Change ${name}` }).closest('li') ?? document.body)

/**
 * Golden state 26, light: a direct message saved: the Slack row and Who the factory answers say so,
 * and Who the factory answers opens on its one-member field, refusing it empty and saving the member
 * in the same place.
 */
export const DirectMessageSaved: Story = {
  args: { section: 'connections', settings: withWays(['slack'], DIRECT) },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(rowOf(canvas, 'Slack').getByText(/^Direct message with/)).toHaveTextContent(
      'Direct message with U0123456789'
    )
    const owners = rowOf(canvas, 'Who the factory answers')
    await expect(
      owners.getByText('The one Slack member who can approve, answer and pause in Slack.')
    ).toBeVisible()
    await expect(owners.getByText(/^In Slack:/)).toHaveTextContent(
      'In Slack: U0123456789, in a direct message'
    )
    await userEvent.click(canvas.getByRole('button', { name: 'Change Who the factory answers' }))
    const member = canvas.getByRole('textbox', { name: 'Slack member ID' })
    await expect(member).toHaveValue('U0123456789')
    await expect(member).toHaveAccessibleDescription(
      'The one person the factory talks with in the direct message (starts with U). To let several people answer, choose a channel in the Slack row.'
    )
    await expect(canvas.queryByLabelText('Slack member IDs, one per line')).toBeNull()
    await userEvent.clear(member)
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(args.save).not.toHaveBeenCalled()
    await expect(member).toHaveFocus()
    await expect(member).toHaveAccessibleDescription(
      expect.stringContaining('Enter a Slack member ID.')
    )
    await userEvent.type(member, 'U0222222222')
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(args.save).toHaveBeenCalledWith('slack', {
      place: 'direct-message',
      channel: null,
      owners: ['U0222222222'],
      botToken: null,
      appToken: null,
    })
  },
}

/**
 * Who the factory answers with a direct message: a refused member shows under its one field; a
 * token refusal of the saved connection, which names no field the row has, shows on the status line
 * with the member draft kept.
 */
export const OwnersRowRefusals: Story = {
  args: {
    section: 'connections',
    settings: withWays(['slack'], DIRECT),
    save: fn<Save>(async (_section, body) =>
      JSON.stringify(body).includes('U0333333333')
        ? { 'slack.owners': NO_MEMBER }
        : { bot_token: CHANNEL_SCOPES }
    ),
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('button', { name: 'Change Who the factory answers' }))
    const member = canvas.getByRole('textbox', { name: 'Slack member ID' })
    await userEvent.clear(member)
    await userEvent.type(member, 'U0333333333')
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(member).toHaveFocus())
    await expect(member).toHaveAccessibleDescription(expect.stringContaining(NO_MEMBER))
    await userEvent.clear(member)
    await userEvent.type(member, 'U0222222222')
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(await canvas.findByRole('alert')).toHaveTextContent(CHANNEL_SCOPES)
    await expect(member).toHaveValue('U0222222222')
  },
}

/**
 * Golden state 27, dark: the Slack row moving from a channel with two members to a direct message:
 * the update block, whose copy control copies the direct message's manifest; the bot token asked
 * for anew; DmPerson empty with the two members in its hint, refused empty and then by the check,
 * the new bot token kept; and the applies note with its moving sentence.
 */
export const SlackRowToADirectMessage: Story = {
  args: {
    section: 'connections',
    settings: withWays(['slack'], TWO_MEMBERS),
    save: fn<Save>(async () => ({ 'slack.owners': NO_MEMBER })),
  },
  globals: { theme: 'dark' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const copied = spyOn(navigator.clipboard, 'writeText').mockResolvedValue(undefined)
    await userEvent.click(canvas.getByRole('button', { name: 'Change Slack' }))
    const channel = canvas.getByRole('radio', { name: 'In a channel' })
    await expect(channel).toBeChecked()
    await expect(channel).toHaveFocus()
    await expect(canvas.queryByText('Update the Slack app first.')).toBeNull()
    await expect(canvas.getByText('Checked before saving. Applies at once.')).toBeVisible()
    await userEvent.click(canvas.getByRole('radio', { name: 'In a direct message with the app' }))
    await expect(canvas.getByText('Update the Slack app first.')).toBeVisible()
    await expect(canvas.getByText(/It needs the permissions for a direct message:/)).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'copy the manifest' }))
    await expect(copied).toHaveBeenCalledWith(args.slackApp.manifests.directMessage)
    await expect(
      canvas.getByText(
        'Checked before saving. Applies at once. What waits for you moves to the direct message, and nothing more is posted in the channel.'
      )
    ).toBeVisible()
    await expect(canvas.queryByLabelText('Channel ID')).toBeNull()
    const person = canvas.getByRole('textbox', { name: 'Slack member ID' })
    await expect(person).toHaveValue('')
    await expect(person).toHaveAccessibleDescription(
      'The one person the factory talks with in the direct message (starts with U). Only this member is answered in Slack and can approve there. Who the factory answers now holds U0123456789, U0222222222; saving keeps only this one.'
    )
    const bot = canvas.getByLabelText('Bot token')
    await expect(bot).toHaveAttribute('type', 'password')
    await userEvent.type(bot, 'xoxb-0003')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).not.toHaveBeenCalled()
    await expect(person).toHaveFocus()
    await expect(person).toHaveAccessibleDescription(
      expect.stringContaining('Enter a Slack member ID.')
    )
    await userEvent.type(person, 'U0333333333')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenCalledWith('slack', {
      place: 'direct-message',
      channel: 'C0123456789',
      owners: ['U0333333333'],
      botToken: 'xoxb-0003',
      appToken: null,
    })
    await waitFor(() => expect(person).toHaveFocus())
    await expect(person).toHaveAccessibleDescription(expect.stringContaining(NO_MEMBER))
    await expect(person).toHaveValue('U0333333333')
    await expect(canvas.getByLabelText('Bot token')).toHaveValue('xoxb-0003')
    // The row's summary still names the saved channel while its form is open.
    await expect(canvas.getByText('Channel')).toHaveTextContent('Channel C0123456789')
  },
}

/**
 * Golden state 27, dark: the Slack row moving back to a channel from a direct message saved with no
 * channel: the update block for a channel, an empty Channel ID refused; then the app-level token the
 * check refuses shows under its own field.
 */
export const SlackRowBackToAChannel: Story = {
  args: {
    section: 'connections',
    settings: withWays(['slack'], DIRECT),
    save: fn<Save>(async () => ({
      app_token: 'Slack refused the app-level token (invalid_auth).',
    })),
  },
  globals: { theme: 'dark' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('button', { name: 'Change Slack' }))
    await expect(
      canvas.getByRole('radio', { name: 'In a direct message with the app' })
    ).toBeChecked()
    await expect(canvas.getByRole('textbox', { name: 'Slack member ID' })).toHaveValue(
      'U0123456789'
    )
    await userEvent.click(canvas.getByRole('radio', { name: 'In a channel' }))
    await expect(canvas.getByText(/It needs the permissions for a channel:/)).toBeVisible()
    await expect(
      canvas.getByText(
        'Checked before saving. Applies at once. What waits for you moves to the channel, and nothing more is posted in the direct message.'
      )
    ).toBeVisible()
    const channel = canvas.getByRole('textbox', { name: 'Channel ID' })
    await expect(channel).toHaveValue('')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).not.toHaveBeenCalled()
    await expect(channel).toHaveFocus()
    await expect(channel).toHaveAccessibleDescription(
      expect.stringContaining('Enter the channel ID.')
    )
    await userEvent.type(channel, 'C0444444444')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenCalledWith('slack', {
      place: 'channel',
      channel: 'C0444444444',
      owners: ['U0123456789'],
      botToken: null,
      appToken: null,
    })
    const app = await canvas.findByLabelText('App-level token')
    await waitFor(() => expect(app).toHaveFocus())
    await expect(app).toHaveAccessibleDescription(
      expect.stringContaining('Slack refused the app-level token (invalid_auth).')
    )
    await expect(canvas.queryByRole('alert')).toBeNull()
  },
}

/**
 * Golden state 28: adding Slack back with a kept direct message: SlackPlaceChoice on the direct
 * message, the saved tokens, DmPerson holding the saved member and no Channel ID; a member the check
 * refuses shows under DmPerson.
 */
export const AddSlackBackKeptDirectMessage: Story = {
  args: {
    section: 'connections',
    settings: withWays(['session'], DIRECT),
    save: fn<Save>(async (_section, body) =>
      JSON.stringify(body).includes('U0333333333') ? { 'slack.owners': NO_MEMBER } : {}
    ),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(
      canvas.getByRole('button', { name: 'Change How you talk with the factory' })
    )
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
    await expect(
      canvas.getByRole('radio', { name: 'In a direct message with the app' })
    ).toBeChecked()
    await expect(canvas.queryByText('Update the Slack app first.')).toBeNull()
    await expect(canvas.getByText(/Saved, ending in Q7mT\./)).toBeVisible()
    await expect(canvas.queryByLabelText('Channel ID')).toBeNull()
    await expect(canvas.queryByLabelText('Slack member IDs, one per line')).toBeNull()
    const person = canvas.getByRole('textbox', { name: 'Slack member ID' })
    await expect(person).toHaveValue('U0123456789')
    await userEvent.clear(person)
    await userEvent.type(person, 'U0333333333')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await waitFor(() => expect(person).toHaveFocus())
    await expect(person).toHaveAccessibleDescription(expect.stringContaining(NO_MEMBER))
    await userEvent.clear(person)
    await userEvent.type(person, 'U0123456789')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenLastCalledWith('ways', {
      ways: ['slack', 'session'],
      slack: {
        place: 'direct-message',
        channel: null,
        owners: ['U0123456789'],
        botToken: null,
        appToken: null,
      },
    })
  },
}

/**
 * Golden state 28: adding Slack with no saved connection and a direct message chosen: three fields,
 * the check with no channel; a check refusing the token's channel permissions shows under the bot
 * token field (the representative case of the Refusal keys for the new connection's check).
 */
export const AddSlackNewDirectMessage: Story = {
  args: {
    section: 'connections',
    settings: {
      ...withWays(['session'], null),
      held: settings.held.filter((h) => !h.credential.startsWith('slack-')),
    },
    slackApp: {
      manifests: { channel: '{}', directMessage: '{}' },
      check: fn(async () => {
        throw new ApiError(400, { bot_token: CHANNEL_SCOPES })
      }),
    },
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(
      canvas.getByRole('button', { name: 'Change How you talk with the factory' })
    )
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
    await userEvent.click(canvas.getByRole('radio', { name: 'In a direct message with the app' }))
    await expect(canvas.queryByLabelText('Channel ID')).toBeNull()
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).not.toHaveBeenCalled()
    for (const [label, why] of [
      ['Bot token', 'Enter the bot token.'],
      ['App-level token', 'Enter the app-level token.'],
      ['Your Slack member ID', 'Enter your Slack member ID.'],
    ] as const) {
      await expect(canvas.getByLabelText(label)).toHaveAccessibleDescription(
        expect.stringContaining(why)
      )
    }
    await userEvent.type(canvas.getByLabelText('Bot token'), 'xoxb-0002')
    await userEvent.type(canvas.getByLabelText('App-level token'), 'xapp-0002')
    await userEvent.type(canvas.getByLabelText('Your Slack member ID'), 'U0123456789')
    await userEvent.tab()
    await waitFor(() =>
      expect(canvas.getByLabelText('Bot token')).toHaveAccessibleDescription(
        expect.stringContaining(CHANNEL_SCOPES)
      )
    )
    await expect(args.slackApp.check).toHaveBeenCalledWith({
      section: 'slack',
      botToken: 'xoxb-0002',
      appToken: 'xapp-0002',
      place: 'direct-message',
      channel: null,
      owner: 'U0123456789',
    })
    await expect(canvas.queryByRole('button', { name: 'Check again' })).toBeNull()
  },
}
