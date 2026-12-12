import type { Meta, StoryObj } from '@storybook/react-vite'
import { type ComponentProps, useState } from 'react'
import { expect, fn, userEvent, within } from 'storybook/test'
import { settings, skills } from '../../fixtures/settings.ts'
import { RoleEditor, roleDraft } from './RoleEditor.tsx'

/** The editor with its draft kept as the workspace keeps it. */
function Editing(props: ComponentProps<typeof RoleEditor>) {
  const [draft, setDraft] = useState(props.draft)
  return (
    <RoleEditor
      {...props}
      draft={draft}
      onChange={(next) => {
        props.onChange(next)
        setDraft(next)
      }}
    />
  )
}

const meta = {
  component: RoleEditor,
  render: (args) => <Editing {...args} />,
  args: {
    role: 'lead',
    draft: roleDraft(settings.config.roles.lead),
    skills,
    onChange: fn(),
  },
} satisfies Meta<typeof RoleEditor>

export default meta
type Story = StoryObj<typeof meta>

/** Moving the lead to Codex clears the model and effort; Codex's levels and skills are offered. */
export const MovedToCodex: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/No skills in .claude\/skills yet/)).toBeVisible()
    await expect(canvas.getByRole('textbox', { name: 'Model' })).toHaveValue('claude-opus-5-5')
    await userEvent.click(canvas.getByRole('radio', { name: 'Codex' }))
    await expect(canvas.getByRole('textbox', { name: 'Model' })).toHaveValue('')
    await expect(canvas.getByRole('combobox', { name: 'Effort' })).toHaveValue('')
    await userEvent.selectOptions(canvas.getByRole('combobox', { name: 'Effort' }), 'xhigh')
    await userEvent.click(canvas.getByRole('checkbox', { name: /payments-domain/ }))
    await expect(args.onChange).toHaveBeenLastCalledWith({
      cli: 'codex',
      model: '',
      effort: 'xhigh',
      skills: ['payments-domain'],
      append: '',
      removed: [],
    })
  },
}

/** OpenCode takes its provider's variant as text; a skill the next CLI cannot load is named. */
export const OpenCodeChosen: Story = {
  args: { role: 'reviewer', draft: roleDraft(settings.config.roles.reviewer) },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('radio', { name: 'OpenCode' }))
    await expect(canvas.getByRole('textbox', { name: 'Effort' })).toHaveValue('')
    await expect(canvas.getByRole('checkbox', { name: /payments-domain/ })).toBeChecked()
    await userEvent.click(canvas.getByRole('radio', { name: 'Claude Code' }))
    await expect(canvas.getByText(/Removed from this role/)).toHaveTextContent(
      'Note: Removed from this role: payments-domain. Claude Code loads skills from .claude/skills only.'
    )
    await expect(canvas.getByRole('radio', { name: 'Claude Code' })).toBeChecked()
  },
}

/** Choosing Antigravity says what its runs load and offers its effort levels up to xhigh. */
export const AgyChosen: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.queryByText(/your own Antigravity hooks/)).toBeNull()
    await userEvent.click(canvas.getByRole('radio', { name: 'Antigravity' }))
    await expect(
      within(canvas.getByRole('group', { name: 'Agent CLI' })).getByText(
        /your own Antigravity hooks/
      )
    ).toHaveTextContent(
      'Note: Runs also use your own Antigravity hooks, skills, MCP servers and plugins, and its built-in skills.'
    )
    await expect(canvas.getByText(/Found in/)).toHaveTextContent(
      "Load alongside the factory's skills. Found in .agents/skills."
    )
    await expect(canvas.getByRole('option', { name: /^xhigh/ })).toBeInTheDocument()
    await expect(canvas.queryByRole('option', { name: /^max/ })).toBeNull()
  },
}

/** A refused skill is said at the role's skills; a saved skill no longer found stays checked. */
export const SkillRefused: Story = {
  args: {
    role: 'reviewer',
    draft: { ...roleDraft(settings.config.roles.reviewer), skills: ['payments-domain', 'gone'] },
    skillsError:
      "gone is not in .agents/skills, where this role's agent loads skills. Put it there, or uncheck it.",
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByRole('group', { name: 'Repository skills' })
    ).toHaveAccessibleDescription(
      "Load alongside the factory's skills. Found in .agents/skills. gone is not in .agents/skills, where this role's agent loads skills. Put it there, or uncheck it."
    )
    await expect(canvas.getByRole('checkbox', { name: 'gone' })).toBeChecked()
    await expect(canvas.getByRole('checkbox', { name: 'gone' })).toHaveAccessibleDescription(
      "Not found in .agents/skills. This role's runs fail until you put it back or uncheck it."
    )
  },
}
