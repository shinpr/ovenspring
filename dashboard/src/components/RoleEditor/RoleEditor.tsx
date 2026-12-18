import { Fragment, type ReactNode, type Ref } from 'react'
import type { Cli, Role, RoleConfig, RoleSection, Skills } from '../../api/types.gen.ts'
import { AGY_LOADS, CLI, ROLE } from '../../lib/vocabulary.ts'
import { CheckGroup, RadioGroup } from '../Choices/Choices.tsx'
import { controlClass, Field, growClass } from '../Field/Field.tsx'
import { Part } from '../Part/Part.tsx'
import { Warning } from '../Warning/Warning.tsx'
import styles from './RoleEditor.module.css'

/** What each role does, under the role tabs. */
export const DUTY: Record<Role, string> = {
  lead: 'Plans sprints, writes requirements and designs, and resolves exceptions.',
  executor: 'Implements tasks, runs checks and corrects findings and CI failures.',
  reviewer: 'Checks documents, code, security and changes from sprint reviews.',
  analyzer: 'Collects the evidence for sprint reviews.',
}

/**
 * The effort levels a CLI takes from a fixed list: Claude Code's `--effort` levels, the levels
 * every Codex model offers, and Antigravity's up to `xhigh`, the highest its Gemini models offer.
 * OpenCode passes its provider's variant, which is free text.
 */
const EFFORTS: Partial<Record<Cli, readonly string[]>> = {
  claude: ['low', 'medium', 'high', 'xhigh', 'max'],
  codex: ['low', 'medium', 'high', 'xhigh', 'max'],
  agy: ['low', 'medium', 'high', 'xhigh'],
}

const ALL_CLIS: readonly Cli[] = ['claude', 'codex', 'opencode', 'agy']

const MODEL_HINT: Record<Cli, ReactNode> = {
  claude: (
    <>
      As Claude Code names it, such as <code>claude-opus-5-5</code>. Leave empty for Claude Code's
      default.
    </>
  ),
  codex: (
    <>
      As Codex names it, such as <code>gpt-6.2-sol</code>. Leave empty for Codex's default.
    </>
  ),
  opencode: (
    <>
      As <code>provider/model</code>, the way OpenCode names it. Leave empty for OpenCode's default.
    </>
  ),
  agy: (
    <>
      As Antigravity names it, such as <code>gemini-4-neon</code>. Leave empty for Antigravity's
      default.
    </>
  ),
}

/** What each effort level does, after its name. */
const LEVEL: Record<string, string> = {
  low: 'lighter reasoning, faster',
  medium: 'balanced',
  high: 'deeper reasoning',
  xhigh: 'extra-high reasoning',
  max: 'maximum reasoning',
}

/** One role's agent as the owner edits it, before it is saved. */
export interface RoleDraft {
  cli: Cli
  model: string
  effort: string
  skills: readonly string[]
  append: string
  /** Skills the last CLI switch unselected, named to the owner until saved or canceled; not saved. */
  removed: readonly string[]
}

export function roleDraft(config: RoleConfig): RoleDraft {
  return {
    cli: config.cli,
    model: config.model ?? '',
    effort: config.effort ?? '',
    skills: config.skills ?? [],
    append: config.append ?? '',
    removed: [],
  }
}

/** What a draft saves: blank model and effort are the CLI's defaults, as the server trims them. */
function saved(draft: RoleDraft): Omit<RoleSection, 'role'> {
  const entered = (value: string): string | null => (value.trim() === '' ? null : value.trim())
  return {
    cli: draft.cli,
    model: entered(draft.model),
    effort: entered(draft.effort),
    skills: [...draft.skills],
    append: draft.append.trim(),
  }
}

/** The `role-edits` entry a draft saves as. */
export function roleSection(role: Role, draft: RoleDraft): RoleSection {
  return { role, ...saved(draft) }
}

/** Whether the draft saves what is saved already; skills compare as a set. */
export function savesAs(draft: RoleDraft, config: RoleConfig): boolean {
  const ours = saved(draft)
  const theirs = saved(roleDraft(config))
  return (
    ours.cli === theirs.cli &&
    ours.model === theirs.model &&
    ours.effort === theirs.effort &&
    ours.append === theirs.append &&
    ours.skills.length === theirs.skills.length &&
    ours.skills.every((s) => theirs.skills.includes(s))
  )
}

/** The draft after choosing `cli`: model and effort are cleared, and skills it cannot load go. */
function switchCli(draft: RoleDraft, cli: Cli, skills: Skills): RoleDraft {
  const loadable = skills[cli].skills.map((s) => s.name)
  const removed = [...new Set([...draft.removed, ...draft.skills])].filter(
    (s) => !loadable.includes(s)
  )
  return {
    ...draft,
    cli,
    model: '',
    effort: '',
    skills: draft.skills.filter((s) => loadable.includes(s)),
    removed,
  }
}

/** Each folder a CLI loads skills from, as code, joined by `word`. */
function folders(dirs: readonly string[], word: string): ReactNode {
  return dirs.map((d, i) => (
    <Fragment key={d}>
      {i > 0 && ` ${word} `}
      <code>{d}</code>
    </Fragment>
  ))
}

function EffortField({ draft, set }: { draft: RoleDraft; set: (d: Partial<RoleDraft>) => void }) {
  const levels = EFFORTS[draft.cli]
  if (levels === undefined) {
    return (
      <Field
        label="Effort"
        hint={
          <>
            The provider's variant, such as <code>high</code>, <code>max</code> or{' '}
            <code>minimal</code>. Leave empty for the default.
          </>
        }
      >
        {(control) => (
          <input
            {...control}
            className={controlClass}
            value={draft.effort}
            onChange={(e) => set({ effort: e.target.value })}
          />
        )}
      </Field>
    )
  }
  return (
    <Field
      label="Effort"
      hint={
        draft.cli === 'codex' ? (
          <>
            The levels every Codex model offers, as <code>model_reasoning_effort</code> takes them.
          </>
        ) : (
          <>
            The levels {CLI[draft.cli]}'s <code>--effort</code> takes.
          </>
        )
      }
    >
      {(control) => (
        <select
          {...control}
          className={controlClass}
          value={draft.effort}
          onChange={(e) => set({ effort: e.target.value })}
        >
          <option value="">
            {draft.cli === 'codex' ? "The model's default" : `${CLI[draft.cli]}'s default`}
          </option>
          {levels.map((e) => (
            <option key={e} value={e}>
              {e}: {LEVEL[e]}
            </option>
          ))}
        </select>
      )}
    </Field>
  )
}

interface Props {
  role: Role
  draft: RoleDraft
  skills: Skills
  onChange: (draft: RoleDraft) => void
  /** Why the role's skills were refused. */
  skillsError?: string | undefined
  /** The chosen CLI's radio, focused when the role is entered. */
  cliRef?: Ref<HTMLDivElement>
  /** The skills group, focused when its skills are refused. */
  skillsRef?: Ref<HTMLDivElement>
}

/** One role's agent, model, effort, repository skills and instructions, edited in place. */
export function RoleEditor({
  role,
  draft,
  skills,
  onChange,
  skillsError,
  cliRef,
  skillsRef,
}: Props) {
  const set = (change: Partial<RoleDraft>): void => onChange({ ...draft, ...change })
  const available = skills[draft.cli]
  const found = available.skills.map((s) => s.name)
  const missing = draft.skills.filter((s) => !found.includes(s))
  return (
    <>
      <Part title="Agent CLI">
        <div ref={cliRef}>
          <RadioGroup
            legend="Agent CLI"
            legendHidden
            value={draft.cli}
            options={ALL_CLIS.map((cli) => ({ value: cli, label: CLI[cli] }))}
            onChange={(cli) => onChange(switchCli(draft, cli, skills))}
            hint="Switching clears model and effort and removes skills the new CLI cannot load."
            after={
              <>
                {draft.removed.length > 0 && (
                  <Warning kind="Note">
                    Removed from this role: {draft.removed.join(', ')}. {CLI[draft.cli]} loads
                    skills from {available.dirs.join(' and ')} only.
                  </Warning>
                )}
                {draft.cli === 'agy' && <Warning kind="Note">{AGY_LOADS}</Warning>}
              </>
            }
          />
        </div>
        <div className={styles['pair']}>
          <Field label="Model" hint={MODEL_HINT[draft.cli]}>
            {(control) => (
              <input
                {...control}
                className={controlClass}
                value={draft.model}
                onChange={(e) => set({ model: e.target.value })}
              />
            )}
          </Field>
          <EffortField draft={draft} set={set} />
        </div>
      </Part>
      <Part title="Repository skills">
        <div ref={skillsRef}>
          <CheckGroup
            legend="Repository skills"
            legendHidden
            hint={
              <>Load alongside the factory's skills. Found in {folders(available.dirs, 'and')}.</>
            }
            values={draft.skills}
            options={[
              ...available.skills.map((s) => ({
                value: s.name,
                label: <code>{s.name}</code>,
                hint: s.description,
              })),
              ...missing.map((name) => ({
                value: name,
                label: <code>{name}</code>,
                hint: (
                  <span className={styles['fail']}>
                    Not found in {available.dirs.join(' or ')}. This role's runs fail until you put
                    it back or uncheck it.
                  </span>
                ),
              })),
            ]}
            onChange={(values) => set({ skills: values })}
            error={skillsError}
            after={
              available.skills.length === 0 &&
              missing.length === 0 && (
                <p className={styles['empty']}>No skills in {available.dirs.join(' or ')} yet.</p>
              )
            }
          />
        </div>
      </Part>
      <Part title="Instructions">
        <Field
          label={`Append to each ${ROLE[role].toLowerCase()} prompt`}
          hint="Added as written to the end of this role's prompts. For what AGENTS.md does not say."
        >
          {(control) => (
            <textarea
              {...control}
              className={`${controlClass} ${growClass}`}
              rows={4}
              placeholder="No additional instructions"
              value={draft.append}
              onChange={(e) => set({ append: e.target.value })}
            />
          )}
        </Field>
      </Part>
    </>
  )
}
