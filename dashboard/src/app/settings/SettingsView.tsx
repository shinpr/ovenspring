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
import type { Reasons, Save, SlackApp } from './TaskForm.tsx'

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

/** How a save of `task` ended, said once the owner has left its form. */
function endedWords(task: SettingsTask, reasons: Reasons): string {
  const uncertain = reasons['uncertain']
  if (uncertain !== undefined) {
    return `${taskName(task)}: ${uncertain}`
  }
  return Object.keys(reasons).length === 0
    ? `Saved · ${taskName(task)}`
    : `Nothing was saved · ${taskName(task)}; its edits were discarded`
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
  // What the status line says about tasks the owner left: edits dropped, or a save still under
  // way and how it ended.
  const [notice, setNotice] = useState<string | undefined>()
  const shown = useRef(section)
  // Which tasks have unsaved edits, as each form says; the roles' drafts are counted apart. Kept
  // by task, since the task opened says it has none before this sees which task was left.
  const edited = useRef<Partial<Record<SettingsTask, boolean>>>({})
  // A save outlives its form when the owner leaves the task, so the view owns which tasks are
  // saving: a task reopened mid-save takes no edit built on the values the save replaces.
  const [sending, setSending] = useState<ReadonlySet<SettingsTask>>(new Set())
  // Tasks left while their save was under way: their form is gone, so the view says how it ended.
  const leftSending = useRef(new Set<SettingsTask>())
  const rolesEdited = roles.edited.length > 0
  const { discard } = roles
  useEffect(() => {
    // Leaving a task drops what was typed in it, except the roles' drafts while the owner checks
    // Access, and except what is being saved; the owner is told what was dropped.
    const left = shown.current
    if (left === section) {
      return
    }
    shown.current = section
    const dropped: string[] = []
    if (sending.has(left)) {
      leftSending.current.add(left)
    } else if (edited.current[left] === true) {
      dropped.push(taskName(left))
    }
    if (keepsRoleDrafts(left) && !keepsRoleDrafts(section) && rolesEdited) {
      dropped.push(taskName('agents'))
      discard()
    }
    const said = [
      ...(sending.has(left) ? [`Saving · ${taskName(left)}`] : []),
      ...(dropped.length === 0 ? [] : [`Unsaved edits discarded · ${dropped.join(', ')}`]),
    ]
    setNotice(said.length === 0 ? undefined : said.join(' · '))
    edited.current[left] = false
  }, [section, rolesEdited, discard, sending])
  const saveFor =
    (task: SettingsTask): Save =>
    async (part, body) => {
      setSending((s) => new Set(s).add(task))
      try {
        const reasons = await save(part, body)
        if (leftSending.current.delete(task)) {
          setNotice(endedWords(task, reasons))
        }
        return reasons
      } finally {
        setSending((s) => {
          const rest = new Set(s)
          rest.delete(task)
          return rest
        })
      }
    }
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
        setNotice(undefined)
      }
    }
    callbacks.current.set(id, made)
    return made
  }
  const linkTo = (task: SettingsTask): string =>
    keepsRoleDrafts(task) ? rolePath(task, role, run) : `/settings/${task}`
  const timing = TIMING[section]
  const shared = { settings, save: saveFor(section), onEdited: onEditedFor(section) }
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
          {notice}
        </p>
        {/* A task's draft starts again from what is saved each time it is opened. */}
        <fieldset key={section} className={styles['task']} disabled={sending.has(section)}>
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
        </fieldset>
      </div>
    </div>
  )
}
