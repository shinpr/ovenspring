import type { Meta, StoryObj } from '@storybook/react-vite'
import { type ComponentProps, useState } from 'react'
import { expect, fn, userEvent, within } from 'storybook/test'
import { settings } from '../../fixtures/settings.ts'
import { AgentsSettings, accessDraft } from './AgentsSettings.tsx'

/** The editor with its draft kept as the Access task keeps it. */
function Editing(props: ComponentProps<typeof AgentsSettings>) {
  const [draft, setDraft] = useState(props.draft)
  return (
    <AgentsSettings
      {...props}
      draft={draft}
      onChange={(next) => {
        props.onChange(next)
        setDraft(next)
      }}
    />
  )
}

const saved = accessDraft(settings.config.agents, settings.config.guard.deny)

const meta = {
  component: AgentsSettings,
  render: (args) => <Editing {...args} />,
  args: {
    draft: saved,
    available: settings.mcp,
    alwaysDenied: settings.alwaysDenied,
    errors: {},
    onChange: fn(),
  },
} satisfies Meta<typeof AgentsSettings>

export default meta
type Story = StoryObj<typeof meta>

/** Choosing Bypass says what it gives up before it is saved. */
export const BypassChosen: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.queryByText(/agents can delete files/)).toBeNull()
    await userEvent.click(canvas.getByRole('radio', { name: 'Bypass' }))
    await expect(canvas.getByText(/agents can delete files/)).toBeVisible()
    await expect(args.onChange).toHaveBeenLastCalledWith({ ...saved, permissions: 'bypass' })
  },
}

/** A server that reaches one of the factory's own services says what agents could do through it. */
export const McpReachingGitHub: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('checkbox', { name: /context7/ })).toBeChecked()
    await expect(canvas.getByRole('checkbox', { name: /github/ })).toHaveAccessibleDescription(
      'Agents could push, merge or approve pull requests through it.'
    )
    await expect(
      canvas.getByText(
        (_, element) =>
          element?.tagName === 'P' &&
          (element.textContent ?? '').startsWith('Always blocked in the shell')
      )
    ).toHaveTextContent(
      "Always blocked in the shell · git push, git commit, gh pr merge, approving a pull request and GitHub's merge and review endpoints."
    )
  },
}

/** A selected server no longer defined stays selected, with what it stops, until unchecked. */
export const MissingServer: Story = {
  args: { draft: { ...saved, mcp: ['context7', 'docs'] } },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const missing = canvas.getByRole('checkbox', { name: /docs/ })
    await expect(missing).toBeChecked()
    await expect(missing).toHaveAccessibleDescription(
      'Runs cannot start. Define it again or uncheck it.'
    )
    await userEvent.click(missing)
    await expect(canvas.queryByRole('checkbox', { name: /docs/ })).toBeNull()
  },
}

/** With no servers defined anywhere, the places searched are named. */
export const NoServers: Story = {
  args: { available: [], draft: { ...saved, mcp: [] } },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/No servers found/)).toHaveTextContent(
      "No servers found in this repository's .mcp.json or your Claude Code or Codex configuration."
    )
  },
}
