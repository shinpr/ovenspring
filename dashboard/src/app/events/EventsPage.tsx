import { useEffect, useRef, useState } from 'react'
import { useSearchParams } from 'react-router'
import { api } from '../../api/client.ts'
import type { EventsPage as Events } from '../../api/types.gen.ts'
import { usePoll } from '../../api/usePoll.ts'
import { RecordDownload } from '../../components/RecordDownload/RecordDownload.tsx'
import { saveFile } from '../../lib/download.ts'
import {
  type Filter,
  issueOptions,
  matching,
  olderBoundary,
  type Row,
  SHOWS,
  shown,
  sprintOptions,
  timeline,
} from '../../lib/timeline.ts'
import { slackChosen } from '../../lib/ways.ts'
import { useShell } from '../Shell.tsx'
import { type Empty, EventsView } from './EventsView.tsx'

/** The events could not be read: the page keeps what it last read, as for a failed request. */
class Unreadable extends Error {}

/** The filter an address names; `sprint=all`, as Activity's links wrote it, narrows nothing. */
function filterOf(params: URLSearchParams): Filter {
  const sprint = params.get('sprint') ?? ''
  return {
    show: SHOWS.find((s) => s === params.get('show')) ?? 'all',
    sprint: sprint === 'all' ? '' : sprint,
    issue: params.get('issue') ?? '',
  }
}

/** The address of `filter`, each part left out when it narrows nothing. */
function paramsOf(filter: Filter): Record<string, string> {
  return Object.fromEntries(
    Object.entries({
      sprint: filter.sprint,
      issue: filter.issue,
      show: filter.show === 'all' ? '' : filter.show,
    }).filter(([, v]) => v !== '')
  )
}

/** What a download of the chosen scope holds and is named: an issue whole, across its sprints,
 * when one is chosen, else the sprint. */
function scopeOf(filter: Filter): { scope: string; name: string } | null {
  if (filter.issue !== '') {
    return {
      scope: `issue:${filter.issue}`,
      name: filter.sprint === '' ? filter.issue : `${filter.issue} across all sprints`,
    }
  }
  return filter.sprint === ''
    ? null
    : { scope: `sprint:${filter.sprint}`, name: `sprint ${filter.sprint}` }
}

/** Events and runs, each read whole on its own, and the sprints Records lists. */
function useSources(show: Filter['show']) {
  const events = usePoll(`timeline-events:${show}`, async (): Promise<Events> => {
    const page = await api.events({ from: '0', ...(show === 'all' ? {} : { show }) })
    if (page.unreadable) {
      throw new Unreadable()
    }
    return page
  })
  const runs = usePoll('timeline-runs', () => api.launches({}))
  const records = usePoll('timeline-sprints', api.sprintRecords)
  const read = events.data !== undefined || runs.data !== undefined
  const lines = events.data?.lines ?? []
  const all = read ? timeline(lines, runs.data ?? [], show) : undefined
  // What the filters choose from: every run, whatever Show keeps, beside the lines read.
  const inventory = show === 'all' || !read ? all : timeline(lines, runs.data ?? [], 'all')
  // Whether anything is recorded at all, whatever the filters keep.
  const recorded = (events.data?.recorded ?? false) || (runs.data?.length ?? 0) > 0
  // Unknown while the events cannot be read, even with lines last read; nothing to say before
  // they first answer.
  const errors = events.failed ? null : events.data?.errorsNow
  const settled =
    (events.data !== undefined || events.failed) && (runs.data !== undefined || runs.failed)
  return { events, runs, records, all, inventory, recorded, errors, settled }
}

/**
 * The matching entries shown for `key`: through the oldest one revealed, which holds its place as
 * newer ones arrive; Show older reveals the next, and once none is left, focus moves to the first
 * entry it revealed. The first window is held only once both sources have answered or failed, so
 * an entry of the slower one is not put behind Show older.
 */
function useWindow(matches: readonly Row[] | undefined, key: string, settled: boolean) {
  const [oldest, setOldest] = useState<{ key: string; id: string } | undefined>()
  const boundary = oldest?.key === key ? oldest.id : undefined
  const rows = matches === undefined ? undefined : shown(matches, boundary)
  const last = rows?.at(-1)?.id
  useEffect(() => {
    if (settled && boundary === undefined && last !== undefined) {
      setOldest({ key, id: last })
    }
  }, [settled, boundary, last, key])
  const more = matches !== undefined && rows !== undefined && rows.length < matches.length
  const revealed = useRef<string | undefined>(undefined)
  useEffect(() => {
    const first = revealed.current
    if (first !== undefined && !more) {
      document.getElementById(first)?.focus()
    }
    revealed.current = undefined
  })
  const older = (): void => {
    if (matches === undefined || rows === undefined) {
      return
    }
    revealed.current = matches[rows.length]?.id
    const id = olderBoundary(matches, rows.length)
    if (id !== undefined) {
      setOldest({ key, id })
    }
  }
  return { rows, more, older }
}

/** How many entries match, said once after the owner changes the filters; a poll says nothing. */
function useAnnouncement(key: string, count: number | undefined) {
  const [announced, setAnnounced] = useState<{ key: string; text: string } | undefined>()
  const changed = useRef<string | undefined>(undefined)
  useEffect(() => {
    if (changed.current === key && count !== undefined) {
      changed.current = undefined
      setAnnounced({ key, text: count === 1 ? '1 record matches.' : `${count} records match.` })
    }
  }, [key, count])
  return {
    text: announced?.key === key ? announced.text : '',
    expect: (next: string): void => {
      changed.current = next
    },
  }
}

/**
 * What the list says when it lists nothing: nothing recorded at all, or nothing matching. Whether
 * anything is recorded does not depend on the filters, Show included.
 */
function emptyOf(
  recorded: boolean,
  matches: readonly Row[] | undefined,
  complete: boolean
): Empty | null {
  if (matches === undefined || matches.length > 0) {
    return null
  }
  if (recorded) {
    return 'no-match'
  }
  return complete ? 'nothing-recorded' : null
}

const keyOf = (filter: Filter): string => `${filter.show}|${filter.sprint}|${filter.issue}`

/**
 * P7 Events and runs at `/events` and `/activity`: every recorded event and agent run, read whole
 * and narrowed here, so a filter never misses an older match. Each source is read on its own:
 * one that fails leaves the other's entries listed, and its own as last read.
 */
export function EventsPage() {
  const [params, setParams] = useSearchParams()
  const { overview } = useShell()
  const filter = filterOf(params)
  const key = keyOf(filter)
  const { events, runs, records, all, inventory, recorded, errors, settled } = useSources(
    filter.show
  )
  const matches = all === undefined ? undefined : matching(all, filter)
  const { rows, more, older } = useWindow(matches, key, settled)
  const announcement = useAnnouncement(key, matches?.length)
  const download = scopeOf(filter)
  return (
    <EventsView
      {...filter}
      sprints={sprintOptions(records.data ?? [], inventory ?? [], filter.sprint)}
      issues={issueOptions(inventory ?? [], events.data?.issues ?? [], filter.issue)}
      onFilter={(change) => {
        // BrowserRouter updates the address before React renders the previous selection.
        const next = { ...filterOf(new URLSearchParams(window.location.search)), ...change }
        announcement.expect(keyOf(next))
        setParams(paramsOf(next))
      }}
      rows={rows}
      empty={emptyOf(recorded, matches, !events.failed && !runs.failed)}
      more={more}
      onOlder={older}
      events={{ failed: events.failed, answeredAt: events.answeredAt }}
      runs={{ failed: runs.failed, answeredAt: runs.answeredAt }}
      attributionIncomplete={events.data?.attributionIncomplete ?? false}
      errors={errors}
      notices={events.data?.notices ?? true}
      slack={slackChosen(overview.data?.ways ?? null)}
      records={records.data ?? []}
      download={
        download !== null && (
          <RecordDownload name={download.name} onDownload={() => saveFile(download.scope)} />
        )
      }
      announcement={announcement.text}
      now={new Date()}
    />
  )
}
