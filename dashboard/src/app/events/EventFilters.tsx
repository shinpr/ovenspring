import type { ReactNode } from 'react'
import { type Filter, type Option, SHOWS, type Show } from '../../lib/timeline.ts'
import styles from './Events.module.css'

const SHOW_WORDS: Record<Show, string> = {
  all: 'Everything',
  errors: 'Errors and when they cleared',
  filter: "The issue filter's drops and failures",
}

interface Props extends Filter {
  sprints: readonly Option[]
  issues: readonly Option[]
  onFilter: (filter: Filter) => void
  /** The download of the selected scope, beside the choices that select it. */
  children?: ReactNode
}

function Choice({
  label,
  value,
  all,
  options,
  onChange,
}: {
  label: string
  value: string
  /** The option that narrows nothing. */
  all: Option
  options: readonly Option[]
  onChange: (value: string) => void
}) {
  return (
    <label>
      <span className={styles['choiceName']}>{label}</span>
      <select className={styles['select']} value={value} onChange={(e) => onChange(e.target.value)}>
        {[all, ...options].map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
    </label>
  )
}

/** Sprint, Issue and Show: each narrows the timeline on its own. */
export function EventFilters({ show, sprint, issue, sprints, issues, onFilter, children }: Props) {
  const filter = { show, sprint, issue }
  return (
    <div className={styles['filters']}>
      <Choice
        label="Sprint"
        value={sprint}
        all={{ value: '', label: 'All sprints' }}
        options={sprints}
        onChange={(value) => onFilter({ ...filter, sprint: value })}
      />
      <Choice
        label="Issue"
        value={issue}
        all={{ value: '', label: 'All issues' }}
        options={issues}
        onChange={(value) => onFilter({ ...filter, issue: value })}
      />
      <Choice
        label="Show"
        value={show}
        all={{ value: 'all', label: SHOW_WORDS.all }}
        options={SHOWS.filter((s) => s !== 'all').map((s) => ({ value: s, label: SHOW_WORDS[s] }))}
        onChange={(value) => onFilter({ ...filter, show: SHOWS.find((s) => s === value) ?? 'all' })}
      />
      {children}
    </div>
  )
}
