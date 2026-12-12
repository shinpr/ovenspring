import { useEffect, useRef, useState } from 'react'
import { Link, useSearchParams } from 'react-router'
import type { LaunchRow, Settings, Skills } from '../../api/types.gen.ts'
import {
  keepsRoleDrafts,
  roleOf,
  rolePath,
  SETTINGS_TASKS,
  type SettingsTask,
  taskName,
} from '../../lib/settings.ts'
import appStyles from '../App.module.css'
import { AccessTask } from './AccessTask.tsx'
import { AgentRoles, SourceRun, useRoleEdits } from './AgentRoles.tsx'
import { CommunicationTask } from './CommunicationTask.tsx'
import { ConnectionsTask } from './ConnectionsTask.tsx'
import { MergingTask } from './MergingTask.tsx'
import { PaceTask } from './PaceTask.tsx'
import { ProductTask } from './ProductTask.tsx'
import styles from './Settings.module.css'
import { StorageTask } from './StorageTask.tsx'
import type { Save, SlackApp } from './TaskForm.tsx'

interface Props {
  section: SettingsTask
  settings: Settings
  skills: Skills
  save: Save
  /** The version that runs; undefined while it is unknown. */
  version: string | undefined
  slackApp: SlackApp
  /** The run the owner came from, once it is read. */
  source?: LaunchRow | undefined
}

/** When a task's changes apply, beside its title. */
const TIMING: Record<SettingsTask, string | undefined> = {
  agents: "From each changed role's next run",
  access: 'Every role · From the next run',
  safety: undefined,
  merging: undefined,
  product: 'From the next start',
  storage: 'From the next run',
  connections: 'Connections checked before saving',
  communication: 'Applies immediately',
}

/**
 * The settings by what the owner comes to change, one task at a time. The roles' drafts are kept
 * here, above the tasks, so they survive a visit to Access for all roles.
 */
export function SettingsView({
  section,
  settings,
  skills,
  save,
  version,
  slackApp,
  source,
}: Props) {
  const [search] = useSearchParams()
  const role = roleOf(search.get('role'))
  const run = search.get('run') ?? undefined
  const roles = useRoleEdits(settings, save)
  const [discarded, setDiscarded] = useState<string | undefined>()
  const shown = useRef(section)
  // Which tasks have unsaved edits, as each form says; the roles' drafts are counted apart. Kept
  // by task, since the task opened says it has none before this sees which task was left.
  const edited = useRef<Partial<Record<SettingsTask, boolean>>>({})
  const rolesEdited = roles.edited.length > 0
  const { discard } = roles
  useEffect(() => {
    // Leaving a task drops what was typed in it, except the roles' drafts while the owner checks
    // Access; the owner is told what was dropped.
    const left = shown.current
    if (left === section) {
      return
    }
    shown.current = section
    const dropped: string[] = []
    if (edited.current[left] === true) {
      dropped.push(taskName(left))
    }
    if (keepsRoleDrafts(left) && !keepsRoleDrafts(section) && rolesEdited) {
      dropped.push(taskName('agents'))
      discard()
    }
    setDiscarded(
      dropped.length === 0 ? undefined : `Unsaved edits discarded · ${dropped.join(', ')}`
    )
    edited.current[left] = false
  }, [section, rolesEdited, discard])
  // One callback per task, so a form's effect runs only when its edited state changes.
  const callbacks = useRef(new Map<SettingsTask, (now: boolean) => void>())
  const onEditedFor = (id: SettingsTask): ((now: boolean) => void) => {
    const known = callbacks.current.get(id)
    if (known !== undefined) {
      return known
    }
    const made = (now: boolean): void => {
      edited.current[id] = now
      if (now) {
        setDiscarded(undefined)
      }
    }
    callbacks.current.set(id, made)
    return made
  }
  const linkTo = (task: SettingsTask): string =>
    keepsRoleDrafts(task) ? rolePath(task, role, run) : `/settings/${task}`
  const timing = TIMING[section]
  const shared = { settings, save, onEdited: onEditedFor(section) }
  return (
    <div className={styles['layout']}>
      <nav className={styles['subnav']} aria-label="Settings">
        {SETTINGS_TASKS.map(([id, name]) => (
          <Link key={id} to={linkTo(id)} aria-current={id === section ? 'page' : undefined}>
            {name}
            {id === 'agents' && section !== 'agents' && rolesEdited && (
              <>
                {' '}
                <span className={styles['edited']}>· Edited</span>
              </>
            )}
          </Link>
        ))}
      </nav>
      <div className={styles['workspace']}>
        {section === 'agents' && source !== undefined && <SourceRun run={source} />}
        <div className={styles['heading']}>
          <h1 className={appStyles['title']}>{taskName(section)}</h1>
          {timing !== undefined && <span className={styles['timing']}>{timing}</span>}
        </div>
        {settings.problem !== null && (
          <p className={styles['refused']} role="alert">
            The factory cannot use these settings as they are: {settings.problem} Correct it here;
            it applies once saved.
          </p>
        )}
        <p className={styles['discarded']} role="status">
          {discarded}
        </p>
        {/* A task's draft starts again from what is saved each time it is opened. */}
        <div key={section}>
          {section === 'agents' && (
            <AgentRoles settings={settings} skills={skills} role={role} run={run} edits={roles} />
          )}
          {section === 'access' && <AccessTask {...shared} />}
          {section === 'safety' && <PaceTask {...shared} />}
          {section === 'merging' && <MergingTask {...shared} />}
          {section === 'product' && <ProductTask {...shared} />}
          {section === 'storage' && <StorageTask {...shared} />}
          {section === 'connections' && <ConnectionsTask {...shared} />}
          {section === 'communication' && (
            <CommunicationTask {...shared} version={version} slackApp={slackApp} />
          )}
        </div>
      </div>
    </div>
  )
}
