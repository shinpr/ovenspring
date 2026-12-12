// Where each setting lives on the Settings page.

import type { Cli, Role, RoleConfig } from '../api/types.gen.ts'

/** The Settings tasks, in the order the page lists them, by slug and full name. */
export const SETTINGS_TASKS = [
  ['agents', 'Agent roles'],
  ['access', 'Access for all roles'],
  ['safety', 'Pace and limits'],
  ['merging', 'Merge and review'],
  ['product', 'Product and previews'],
  ['storage', 'Agreements and knowledge'],
  ['connections', 'GitHub and issue tracker'],
  ['communication', 'Communication'],
] as const

export type SettingsTask = (typeof SETTINGS_TASKS)[number][0]

/** The task Settings opens on when none is named. */
export const FIRST_TASK: SettingsTask = 'agents'

export function settingsTask(slug: string | undefined): SettingsTask | undefined {
  return SETTINGS_TASKS.find(([id]) => id === slug)?.[0]
}

export function taskName(task: SettingsTask): string {
  return SETTINGS_TASKS.find(([id]) => id === task)?.[1] ?? ''
}

/** The two tasks role drafts survive moving between. */
export function keepsRoleDrafts(task: SettingsTask): task is 'agents' | 'access' {
  return task === 'agents' || task === 'access'
}

export const ROLES: readonly Role[] = ['lead', 'executor', 'reviewer', 'analyzer']

/** The role a link names, or the lead when it names none or no role. */
export function roleOf(value: string | null): Role {
  return ROLES.find((r) => r === value) ?? 'lead'
}

/** The address of a role on a role-keeping task, with the run the owner came from. */
export function rolePath(task: 'agents' | 'access', role: Role, run: string | undefined): string {
  const query = new URLSearchParams({ role })
  if (run !== undefined) {
    query.set('run', run)
  }
  return `/settings/${task}?${query.toString()}`
}

/** The task that holds a setting the server names by its configuration section. */
const TASK_OF: Record<string, SettingsTask> = {
  general: 'connections',
  tracker: 'connections',
  slack: 'communication',
  notices: 'communication',
  ways: 'communication',
  agents: 'access',
  guard: 'access',
  roles: 'agents',
  review: 'merging',
  limits: 'safety',
  app: 'product',
}

export function settingsPath(section: string): string {
  return `/settings/${TASK_OF[section] ?? 'connections'}`
}

/** A role setting a run records. */
export type RunSetting = 'cli' | 'model' | 'effort'

/** How a role's saved settings stand to what one of its runs recorded. */
export interface FutureRuns {
  /** The settings saved as the run recorded them. */
  same: RunSetting[]
  /**
   * The saved values that differ from the run's, `null` for the CLI's default; under another CLI
   * every saved value, since model and effort compare only within one CLI.
   */
  changed: Array<{ setting: 'cli'; now: Cli } | { setting: 'model' | 'effort'; now: string | null }>
  /**
   * The role leaves its model to the CLI's default, which need not be the model the run named:
   * `ran` is that model, or `null` when the run named none.
   */
  defaultModel: { ran: string | null } | null
}

/** Compares a role's saved settings with the CLI, model and effort one of its runs recorded. */
export function futureRuns(
  run: { cli: Cli; model: string | null; effort: string | null },
  saved: RoleConfig
): FutureRuns {
  // Unset and absent both leave the choice to the CLI's default.
  const model = saved.model ?? null
  const effort = saved.effort ?? null
  if (saved.cli !== run.cli) {
    return {
      same: [],
      changed: [
        { setting: 'cli', now: saved.cli },
        { setting: 'model', now: model },
        { setting: 'effort', now: effort },
      ],
      defaultModel: null,
    }
  }
  const out: FutureRuns = { same: ['cli'], changed: [], defaultModel: null }
  if (model === null) {
    out.defaultModel = { ran: run.model }
  } else if (model === run.model) {
    out.same.push('model')
  } else {
    out.changed.push({ setting: 'model', now: model })
  }
  if (effort === run.effort) {
    out.same.push('effort')
  } else {
    out.changed.push({ setting: 'effort', now: effort })
  }
  return out
}
