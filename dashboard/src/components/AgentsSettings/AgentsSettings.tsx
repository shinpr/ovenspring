import { Fragment } from 'react'
import type {
  AccessSection,
  AgentsConfig,
  Available,
  Permissions,
  Shown,
} from '../../api/types.gen.ts'
import { CheckGroup, RadioGroup } from '../Choices/Choices.tsx'
import { controlClass, Field, growClass } from '../Field/Field.tsx'
import { Part } from '../Part/Part.tsx'
import { Warning } from '../Warning/Warning.tsx'
import styles from './AgentsSettings.module.css'

/** What every role shares, as the owner edits it before saving. */
export interface AccessDraft {
  permissions: Permissions
  mcp: readonly string[]
  /** The owner's own denied command patterns, one per line as typed. */
  deny: string
}

export function accessDraft(agents: AgentsConfig, deny: readonly string[]): AccessDraft {
  return { permissions: agents.permissions, mcp: agents.mcp ?? [], deny: deny.join('\n') }
}

const lines = (text: string): string[] =>
  text
    .split('\n')
    .map((l) => l.trim())
    .filter((l) => l !== '')

/** The `access` save a draft sends. */
export function accessSection(draft: AccessDraft): AccessSection {
  return {
    agents: { permissions: draft.permissions, mcp: [...draft.mcp] },
    guard: { deny: lines(draft.deny) },
  }
}

/** Whether two drafts save the same: servers compare as a set, patterns as the server keeps them. */
export function sameAccess(a: AccessDraft, b: AccessDraft): boolean {
  const [x, y] = [accessSection(a), accessSection(b)]
  const servers = (s: AccessSection): readonly string[] => s.agents.mcp
  return (
    x.agents.permissions === y.agents.permissions &&
    servers(x).length === servers(y).length &&
    servers(x).every((m) => servers(y).includes(m)) &&
    x.guard.deny.join('\n') === y.guard.deny.join('\n')
  )
}

/** What an agent could do through a server that reaches one of the factory's own services. */
const REACHES: Record<string, string> = {
  github: 'Agents could push, merge or approve pull requests through it.',
  linear: 'Agents could change issues through it.',
  slack: 'Agents could post as the factory through it.',
}

interface Props {
  draft: AccessDraft
  /** The MCP servers the owner has defined, which launches may be allowed to use. */
  available: readonly Available[]
  /** What no agent runs, whatever the owner sets. */
  alwaysDenied: readonly Shown[]
  onChange: (draft: AccessDraft) => void
  /** Why a value was refused, by its configuration key. */
  errors: Readonly<Partial<Record<string, string>>>
}

/** The permission mode, MCP servers and denied commands every role shares. */
export function AgentsSettings({ draft, available, alwaysDenied, onChange, errors }: Props) {
  const set = (change: Partial<AccessDraft>): void => onChange({ ...draft, ...change })
  const known = new Set(available.map((s) => s.name))
  const gone = draft.mcp.filter((name) => !known.has(name))
  return (
    <>
      <Part title="Permission mode">
        <RadioGroup
          legend="Permission mode"
          legendHidden
          value={draft.permissions}
          options={[
            {
              value: 'auto',
              label: 'Auto (default)',
              hint: 'Each CLI checks risky actions. If it refuses, the lead tries another way or asks you.',
            },
            {
              value: 'bypass',
              label: 'Bypass',
              hint: 'Skip CLI permission checks on every run.',
            },
          ]}
          onChange={(permissions) => set({ permissions })}
          error={errors['agents.permissions']}
          after={
            draft.permissions === 'bypass' && (
              <Warning>
                agents can delete files, rewrite worktree history and run any command the denied
                commands below allow. Pushes, merges, approvals and your denied commands are still
                stopped.
              </Warning>
            )
          }
        />
      </Part>
      <Part title="MCP servers">
        {available.length === 0 && gone.length === 0 ? (
          <p className={styles['hint']}>
            No servers found in this repository's <code>.mcp.json</code> or your Claude Code or
            Codex configuration.
          </p>
        ) : (
          <CheckGroup
            legend="MCP servers"
            legendHidden
            hint="Every role gets the servers you select. Antigravity also loads its own."
            values={draft.mcp}
            options={[
              ...available.map((s) => ({
                value: s.name,
                label: (
                  <>
                    <b>{s.name}</b> <span className={styles['source']}>from {s.source}</span>
                  </>
                ),
                ...(s.reaches.length === 0
                  ? {}
                  : {
                      hint: (
                        <span className={styles['fail']}>
                          {s.reaches
                            .map((r) => REACHES[r] ?? `Agents could reach ${r} through it.`)
                            .join(' ')}
                        </span>
                      ),
                    }),
              })),
              ...gone.map((name) => ({
                value: name,
                label: (
                  <>
                    <b>{name}</b> <span className={styles['source']}>no longer defined</span>
                  </>
                ),
                hint: (
                  <span className={styles['fail']}>
                    Runs cannot start. Define it again or uncheck it.
                  </span>
                ),
              })),
            ]}
            onChange={(mcp) => set({ mcp })}
            error={errors['agents.mcp']}
          />
        )}
      </Part>
      <Part title="Denied commands">
        <p className={styles['always']}>
          <b>Always blocked in the shell</b> ·{' '}
          {alwaysDenied.map((d, i) => (
            <Fragment key={d.text}>
              {i > 0 && (i === alwaysDenied.length - 1 ? ' and ' : ', ')}
              {d.kind === 'command' ? <code>{d.text}</code> : d.text}
            </Fragment>
          ))}
          .
        </p>
        <Field
          label="Additional patterns, one per line"
          hint={
            <>
              Each command in a chain is checked separately. <code>*</code> matches any text. Keep
              production credentials off this machine.
            </>
          }
          error={errors['guard.deny']}
        >
          {(control) => (
            <textarea
              {...control}
              className={`${controlClass} ${growClass}`}
              rows={3}
              value={draft.deny}
              onChange={(e) => set({ deny: e.target.value })}
            />
          )}
        </Field>
      </Part>
    </>
  )
}
