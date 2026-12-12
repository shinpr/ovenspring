// Agent roles: every role's draft is kept above the Settings tasks, so it survives a visit to
// Access for all roles, and the changed roles are saved or canceled together.

import { useEffect, useRef, useState } from 'react'
import { Link, useLocation, useNavigate } from 'react-router'
import type { LaunchRow, Role, Settings, Skills } from '../../api/types.gen.ts'
import {
  DUTY,
  type RoleDraft,
  RoleEditor,
  roleDraft,
  roleSection,
  savesAs,
} from '../../components/RoleEditor/RoleEditor.tsx'
import { runPath } from '../../components/RunLine/RunLine.tsx'
import { ROLES, rolePath } from '../../lib/settings.ts'
import { dayAndClock } from '../../lib/time.ts'
import { CLI, ROLE, STEP_NAME } from '../../lib/vocabulary.ts'
import styles from './AgentRoles.module.css'
import settingsStyles from './Settings.module.css'
import { type Outcome, type Reasons, type Save, TaskForm } from './TaskForm.tsx'

/** The roles' unsaved edits, and what their last save or cancel came to. */
export interface RoleEdits {
  /** The role's draft, or its saved values while it has none. */
  draftOf: (role: Role) => RoleDraft
  change: (role: Role, draft: RoleDraft) => void
  /** The roles whose drafts save something other than what is saved. */
  edited: readonly Role[]
  errors: Reasons
  outcome: Outcome | undefined
  /** The refused role, a new value at each refusal, for its skills to take the focus. */
  refused: { role: Role } | undefined
  saving: boolean
  /** Saves every edited role at once; resolves to the role refused, if one was. */
  save: () => Promise<Role | undefined>
  cancel: () => void
  /** Drops the drafts without a word, for the workspace to say they were discarded. */
  discard: () => void
}

const NOT_SAVED = 'Nothing was saved'

/** The role a refusal names by its key, such as `roles.executor.skills`. */
function refusedRole(errors: Reasons): Role | undefined {
  return ROLES.find((role) => Object.keys(errors).some((key) => key.startsWith(`roles.${role}.`)))
}

export function useRoleEdits(settings: Settings, save: Save): RoleEdits {
  const saved = settings.config.roles
  const [drafts, setDrafts] = useState<Partial<Record<Role, RoleDraft>>>({})
  const [errors, setErrors] = useState<Reasons>({})
  const [outcome, setOutcome] = useState<Outcome | undefined>()
  const [refused, setRefused] = useState<{ role: Role } | undefined>()
  const [saving, setSaving] = useState(false)
  const draftOf = (role: Role): RoleDraft => drafts[role] ?? roleDraft(saved[role])
  const edited = ROLES.filter((role) => {
    const draft = drafts[role]
    return draft !== undefined && !savesAs(draft, saved[role])
  })
  const clear = (): void => {
    setDrafts({})
    setErrors({})
    setRefused(undefined)
  }
  return {
    draftOf,
    change: (role, draft) => {
      setDrafts((d) => ({ ...d, [role]: draft }))
      setOutcome(undefined)
    },
    edited,
    errors,
    outcome,
    refused,
    saving,
    save: async () => {
      // What this save sends: a role edited while it is under way stays a draft once it is saved.
      const sent = drafts
      setSaving(true)
      try {
        const reasons = await save('role-edits', {
          roles: edited.map((each) => roleSection(each, draftOf(each))),
        })
        if (Object.keys(reasons).length === 0) {
          setDrafts((current) => {
            const kept: Partial<Record<Role, RoleDraft>> = {}
            for (const each of ROLES) {
              const later = current[each]
              if (later !== undefined && later !== sent[each]) {
                kept[each] = later
              }
            }
            return kept
          })
          setErrors({})
          setRefused(undefined)
          setOutcome({ text: 'Role changes saved.', failed: false, focus: true })
          return undefined
        }
        setErrors(reasons)
        const uncertain = reasons['uncertain']
        if (uncertain !== undefined) {
          setOutcome({ text: uncertain, failed: true, focus: true })
          return undefined
        }
        const role = refusedRole(reasons)
        if (role === undefined) {
          const why = Object.values(reasons).join(' ')
          setOutcome({ text: `${NOT_SAVED}: ${why}`, failed: true, focus: true })
          return undefined
        }
        setRefused({ role })
        setOutcome({
          text: `${NOT_SAVED}. Correct ${ROLE[role]} and save the roles again.`,
          failed: true,
          focus: false,
        })
        return role
      } finally {
        setSaving(false)
      }
    },
    cancel: () => {
      clear()
      setOutcome({ text: 'All role changes discarded.', failed: false, focus: true })
    },
    discard: () => {
      clear()
      setOutcome(undefined)
    },
  }
}

interface Props {
  settings: Settings
  skills: Skills
  role: Role
  /** The run the owner came from, by id, kept on every link of the pair. */
  run: string | undefined
  edits: RoleEdits
}

/** The role tabs, the selected role's fields, and the actions for every edited role. */
export function AgentRoles({ settings, skills, role, run, edits }: Props) {
  const navigate = useNavigate()
  const { key } = useLocation()
  const tabs = useRef<Partial<Record<Role, HTMLAnchorElement | null>>>({})
  const cli = useRef<HTMLDivElement>(null)
  const skillGroup = useRef<HTMLDivElement>(null)
  const shown = useRef<Role | undefined>(undefined)
  const focused = useRef(edits.refused)
  useEffect(() => {
    const before = shown.current
    shown.current = role
    if (edits.refused !== focused.current && edits.refused?.role === role) {
      focused.current = edits.refused
      skillGroup.current?.querySelector<HTMLElement>('input')?.focus()
      return
    }
    if (before !== undefined && before !== role) {
      tabs.current[role]?.focus()
    } else if (before === undefined && key !== 'default') {
      // Entered from elsewhere in the dashboard: straight to the role's CLI.
      cli.current?.querySelector<HTMLElement>('input:checked')?.focus()
    }
  }, [role, edits.refused, key])
  const { agents } = settings.config
  const servers = agents.mcp ?? []
  const count = edits.edited.length
  return (
    <>
      <p className={styles['shared']}>
        <Link to={rolePath('access', role, run)}>Access for all roles</Link> ·{' '}
        {agents.permissions === 'auto' ? 'Auto' : 'Bypass'} · MCP servers ·{' '}
        {servers.length === 0 ? 'None' : servers.join(', ')}
      </p>
      <nav className={styles['roles']} aria-label="Roles">
        {ROLES.map((r) => {
          const draft = edits.draftOf(r)
          return (
            <Link
              key={r}
              ref={(a) => {
                tabs.current[r] = a
              }}
              to={rolePath('agents', r, run)}
              aria-current={r === role ? 'page' : undefined}
            >
              <b>
                {ROLE[r]}
                {edits.edited.includes(r) && (
                  <>
                    {' '}
                    <span className={settingsStyles['edited']}>· Edited</span>
                  </>
                )}
              </b>
              <span className={styles['model']}>
                {draft.model.trim() === '' ? 'Default model' : draft.model}
              </span>
              <span className={styles['engine']}>
                {CLI[draft.cli]} · {draft.effort.trim() === '' ? 'Default effort' : draft.effort}
              </span>
            </Link>
          )
        })}
      </nav>
      <p className={styles['duty']}>{DUTY[role]}</p>
      <TaskForm
        name={`${ROLE[role]} role`}
        edited={count > 0}
        saving={edits.saving}
        saveLabel={count === 0 ? 'Save roles' : `Save ${count} role${count === 1 ? '' : 's'}`}
        cancelLabel="Cancel all"
        outcome={edits.outcome}
        onSave={() => {
          const saving = async (): Promise<void> => {
            const refused = await edits.save()
            if (refused !== undefined && refused !== role) {
              await navigate(rolePath('agents', refused, run))
            }
          }
          saving().catch(() => undefined)
        }}
        onCancel={edits.cancel}
      >
        <RoleEditor
          key={role}
          role={role}
          draft={edits.draftOf(role)}
          skills={skills}
          onChange={(draft) => edits.change(role, draft)}
          skillsError={edits.errors[`roles.${role}.skills`]}
          cliRef={cli}
          skillsRef={skillGroup}
        />
      </TaskForm>
    </>
  )
}

/** The run the owner came from: its step, issue and when it started, linking back to it. */
export function SourceRun({ run }: { run: LaunchRow }) {
  return (
    <Link className={styles['source']} to={runPath(run.id)}>
      <span aria-hidden="true">← </span>
      <span className={styles['hidden']}>Back to the run: </span>
      {STEP_NAME[run.step]} · {run.issue ?? 'No issue'} · {dayAndClock(run.startedAt)}
    </Link>
  )
}
