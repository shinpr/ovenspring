import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, fn, userEvent, waitFor, within } from 'storybook/test'
import type { Config, Settings } from '../../api/types.gen.ts'
import { settings, skills } from '../../fixtures/settings.ts'
import { SettingsView } from './SettingsView.tsx'
import type { Save } from './sections.tsx'

const meta = {
  component: SettingsView,
  args: { section: 'agents', settings, skills, save: fn(async () => ({})) },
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

/**
 * Connections with the Coding agent session row open: Off is saved until the owner turns it on, and
 * saving On writes only the owner-session section.
 */
export const OwnerSession: Story = {
  args: { section: 'connections' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('button', { name: 'Change Coding agent session' }))
    const group = canvas.getByRole('group', { name: 'Coding agent session' })
    await expect(within(group).getByRole('radio', { name: 'Off (default)' })).toHaveFocus()
    await userEvent.click(within(group).getByRole('radio', { name: 'On' }))
    await userEvent.click(canvas.getByRole('button', { name: 'Save' }))
    await expect(args.save).toHaveBeenCalledWith('owner-session', { mcp: true })
  },
}
