// Records' timeline: recorded events and agent runs as one list, newest first, narrowed by sprint
// and issue before it is windowed, so no older match hides behind the first page.

import type { EndedSprint, EventLine, IssueTitle, LaunchRow } from '../api/types.gen.ts'
import { clock, day, localDay } from './time.ts'

/** One entry of the timeline, identified by where it was recorded. */
export type Row =
  | {
      source: 'event'
      id: string
      at: string
      issue: string | null
      sprint: string | null
      line: EventLine
    }
  | {
      source: 'run'
      id: string
      at: string
      issue: string | null
      sprint: string | null
      run: LaunchRow
    }

export const SHOWS = ['all', 'errors', 'filter'] as const
export type Show = (typeof SHOWS)[number]

/** What the timeline keeps: every field empty keeps everything. */
export interface Filter {
  show: Show
  /** A sprint id, or empty for all sprints. */
  sprint: string
  /** An issue key, or empty for every issue. */
  issue: string
}

/** How many entries show first, and how many more each "Show older records" adds. */
const FIRST_ROWS = 15
const OLDER_ROWS = 50

function eventRow(line: EventLine): Row {
  return {
    source: 'event',
    id: `event-${line.seq}`,
    at: line.at,
    issue: line.issue?.key ?? null,
    sprint: line.sprint?.id ?? null,
    line,
  }
}

/** A run, placed by when it started. */
function runRow(run: LaunchRow): Row {
  return {
    source: 'run',
    id: `run-${run.id}`,
    at: run.startedAt,
    issue: run.issue,
    sprint: run.sprint,
    run,
  }
}

/** A moment to order by; none for a time that was not recorded or cannot be read. */
function instant(at: string): number | null {
  const time = Date.parse(at)
  return Number.isNaN(time) ? null : time
}

/** Newest first; undated entries last; at the same moment an event before a run, then the later
 * recorded first. */
function newestFirst(a: Row, b: Row): number {
  const [ta, tb] = [instant(a.at), instant(b.at)]
  if (ta !== tb) {
    if (ta === null) {
      return 1
    }
    return tb === null ? -1 : tb - ta
  }
  if (a.source === 'event' && b.source === 'event') {
    return b.line.seq - a.line.seq
  }
  if (a.source !== b.source) {
    return a.source === 'event' ? -1 : 1
  }
  return b.id.localeCompare(a.id)
}

/** Every entry the sources hold, newest first; runs only when the filter shows everything. */
export function timeline(
  lines: readonly EventLine[],
  runs: readonly LaunchRow[],
  show: Show
): Row[] {
  return [...lines.map(eventRow), ...(show === 'all' ? runs.map(runRow) : [])].sort(newestFirst)
}

/** The entries of `sprint` and `issue`, by the attribution each recorded; empty keeps all. */
export function matching(rows: readonly Row[], filter: Filter): Row[] {
  return rows.filter(
    (r) =>
      (filter.sprint === '' || r.sprint === filter.sprint) &&
      (filter.issue === '' || r.issue === filter.issue)
  )
}

/**
 * The entries shown: through the oldest one revealed, so entries that arrive above it add to the
 * list and none shown moves out; the first few when nothing is revealed yet.
 */
export function shown(rows: readonly Row[], oldest: string | undefined): Row[] {
  const at = oldest === undefined ? -1 : rows.findIndex((r) => r.id === oldest)
  return at === -1 ? rows.slice(0, FIRST_ROWS) : rows.slice(0, at + 1)
}

/** The oldest entry once the next older ones are revealed. */
export function olderBoundary(rows: readonly Row[], count: number): string | undefined {
  return rows[Math.min(count - 1 + OLDER_ROWS, rows.length - 1)]?.id
}

export interface Option {
  value: string
  label: string
}

/**
 * Every issue the history holds, the one with the latest entry first, each with its known title;
 * a selected key the history lacks is kept as it was given.
 */
export function issueOptions(
  rows: readonly Row[],
  issues: readonly IssueTitle[],
  selected: string
): Option[] {
  const titles = new Map<string, string | null>()
  for (const r of rows) {
    if (r.issue !== null && !titles.has(r.issue)) {
      titles.set(r.issue, r.source === 'run' ? r.run.issueTitle : null)
    }
  }
  for (const i of issues) {
    titles.set(i.key, i.title ?? titles.get(i.key) ?? null)
  }
  if (selected !== '' && !titles.has(selected)) {
    titles.set(selected, null)
  }
  return [...titles].map(([key, title]) => ({
    value: key,
    label: title === null ? key : `${key} ${title}`,
  }))
}

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']

/** When a sprint began, as its id records it: "YYYYMMDD-HHMM…". */
function begunById(id: string): { day: string; clock: string } | undefined {
  const parts = /^\d{4}(\d{2})(\d{2})-(\d{2})(\d{2})/.exec(id)
  if (parts === null) {
    return undefined
  }
  const [, month = '', date = '', hour = '', minute = ''] = parts
  const named = MONTHS.at(Number(month) - 1)
  return named === undefined || Number(month) < 1
    ? undefined
    : { day: `${named} ${Number(date)}`, clock: `${hour}:${minute}` }
}

/** When a sprint began, from its record, else its id; none for an id that records no time. */
function begun(
  id: string,
  records: readonly EndedSprint[]
): { day: string; clock: string } | undefined {
  const startedAt = records.find((s) => s.id === id)?.startedAt
  return startedAt === null || startedAt === undefined
    ? begunById(id)
    : { day: day(startedAt), clock: clock(startedAt) }
}

/** A sprint by when it began: "Dec 9", "Dec 9, 14:00" beside another of that day, else its id. */
export function sprintLabel(id: string, records: readonly EndedSprint[], sameDay = false): string {
  const at = begun(id, records)
  if (at === undefined) {
    return id
  }
  return sameDay ? `${at.day}, ${at.clock}` : at.day
}

/**
 * Every sprint the records list, current first then newest, followed by any other the history
 * names, each by when it began; a selected id neither holds is kept as it was given.
 */
export function sprintOptions(
  records: readonly EndedSprint[],
  rows: readonly Row[],
  selected: string
): Option[] {
  const ids = records.map((s) => s.id)
  const named = [...new Set(rows.flatMap((r) => (r.sprint === null ? [] : [r.sprint])))]
    .filter((id) => !ids.includes(id))
    .sort()
    .reverse()
  const all = [...ids, ...named]
  if (selected !== '' && !all.includes(selected)) {
    all.push(selected)
  }
  const days = all.map((id) => sprintLabel(id, records))
  return all.map((id, i) => ({
    value: id,
    label: sprintLabel(id, records, days.filter((d) => d === days[i]).length > 1),
  }))
}

/** A row's time on its day's list: the clock, or a dash where none was recorded. */
export function rowClock(row: Row): string {
  return instant(row.at) === null ? '—' : clock(row.at)
}

/**
 * Entries grouped by the local day they fall on (`YYYY-MM-DD`), in their order; undated ones
 * together last, under `null`.
 */
export function byDay(rows: readonly Row[]): Array<[string | null, Row[]]> {
  const groups: Array<[string | null, Row[]]> = []
  for (const row of rows) {
    const key = instant(row.at) === null ? null : localDay(row.at)
    const last = groups.at(-1)
    if (last?.[0] === key) {
      last[1].push(row)
    } else {
      groups.push([key, [row]])
    }
  }
  return groups
}
