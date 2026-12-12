import { describe, expect, it } from 'vitest'
import type { EndedSprint, EventLine, LaunchRow } from '../api/types.gen.ts'
import { ended, runs } from '../fixtures/issue.ts'
import {
  byDay,
  issueOptions,
  matching,
  olderBoundary,
  shown,
  sprintOptions,
  timeline,
} from './timeline.ts'

const A = '20261201-0900'
const B = '20261208-0900'

function event(seq: number, at: string, issue: string | null, sprint: string | null): EventLine {
  return {
    seq,
    at,
    kind: 'committed',
    fields: {},
    issue: issue === null ? null : { key: issue, known: true },
    sprint: sprint === null ? null : { id: sprint, purpose: null, listed: true },
    error: null,
  }
}

function launch(id: string, startedAt: string, issue: string, sprint: string | null): LaunchRow {
  const [base] = runs
  if (base === undefined) {
    throw new Error('the fixture has no runs')
  }
  return { ...base, id, startedAt, endedAt: null, issue, sprint, issueTitle: null }
}

const ids = (rows: ReadonlyArray<{ id: string }>): string[] => rows.map((r) => r.id)

describe('timeline', () => {
  it('orders events and runs by when each happened or started, an event first at the same moment', () => {
    const rows = timeline(
      [
        event(0, '2026-12-01T10:00:00Z', 'GH-5', A),
        event(1, '2026-12-08T10:05:00Z', 'GH-5', B),
        event(2, '', null, null),
        event(3, '2026-12-08T10:00:00Z', 'GH-5', B),
      ],
      [
        launch('x.1', '2026-12-08T10:00:00Z', 'GH-5', B),
        launch('w.1', '2026-12-08T09:00:00Z', 'GH-5', B),
      ],
      'all'
    )

    expect(ids(rows)).toEqual(['event-1', 'event-3', 'run-x.1', 'run-w.1', 'event-0', 'event-2'])
  })

  it('leaves runs out of an event-only choice', () => {
    const rows = timeline(
      [event(0, '2026-12-01T10:00:00Z', 'GH-5', A)],
      [launch('x.1', '2026-12-08T10:00:00Z', 'GH-5', B)],
      'errors'
    )

    expect(ids(rows)).toEqual(['event-0'])
  })
})

describe('matching', () => {
  it("keeps the entries recorded in the sprint for the issue, never a reopened issue's later sprint", () => {
    const rows = timeline(
      [event(0, '2026-12-01T10:00:00Z', 'GH-5', A), event(1, '2026-12-08T10:00:00Z', 'GH-5', B)],
      [
        launch('x.1', '2026-12-01T11:00:00Z', 'GH-5', A),
        launch('y.1', '2026-12-01T12:00:00Z', 'GH-6', A),
      ],
      'all'
    )

    expect(ids(matching(rows, { show: 'all', sprint: A, issue: 'GH-5' }))).toEqual([
      'run-x.1',
      'event-0',
    ])
    expect(ids(matching(rows, { show: 'all', sprint: '', issue: 'GH-5' }))).toHaveLength(3)
  })
})

describe('shown and olderBoundary', () => {
  const rows = Array.from({ length: 80 }, (_, i) =>
    event(79 - i, new Date(Date.UTC(2026, 11, 1, 0, 79 - i)).toISOString(), null, null)
  )
    .map((line) => timeline([line], [], 'all')[0])
    .filter((r) => r !== undefined)

  it('shows the newest 15, then 50 more, then the rest', () => {
    expect(shown(rows, undefined)).toHaveLength(15)
    const fifteen = olderBoundary(rows, 15)
    expect(shown(rows, fifteen)).toHaveLength(65)
    expect(shown(rows, olderBoundary(rows, 65))).toHaveLength(80)
  })

  it('keeps every revealed entry when a newer one arrives above them', () => {
    const boundary = olderBoundary(rows, 15)
    const arrived = timeline(
      [
        event(80, '2026-12-02T00:00:00Z', null, null),
        ...rows.flatMap((r) => (r.source === 'event' ? [r.line] : [])),
      ],
      [],
      'all'
    )

    expect(ids(shown(arrived, boundary))).toEqual(['event-80', ...ids(shown(rows, boundary))])
  })
})

describe('issueOptions', () => {
  it('lists each issue once, the latest first, with its title, keeping a selected key the history lacks', () => {
    const rows = timeline(
      [event(0, '2026-12-01T10:00:00Z', 'GH-5', A)],
      [{ ...launch('x.1', '2026-12-08T10:00:00Z', 'GH-6', B), issueTitle: 'Reminders' }],
      'all'
    )

    expect(issueOptions(rows, [{ key: 'GH-5', title: 'Rates' }], 'GH-9')).toEqual([
      { value: 'GH-6', label: 'GH-6 Reminders' },
      { value: 'GH-5', label: 'GH-5 Rates' },
      { value: 'GH-9', label: 'GH-9' },
    ])
  })
})

describe('sprintOptions', () => {
  it('names each sprint by the day it began, current first, then any other the history names', () => {
    const [base] = ended
    if (base === undefined) {
      throw new Error('the fixture has an ended sprint')
    }
    const records: EndedSprint[] = [
      { ...base, id: B, startedAt: '2026-12-08T09:00:00Z' },
      { ...base, id: A, startedAt: '2026-12-01T09:00:00Z' },
    ]
    const rows = timeline([event(0, '2026-11-24T10:00:00Z', 'GH-1', '20261124-0930')], [], 'all')

    expect(sprintOptions(records, rows, '')).toEqual([
      { value: B, label: 'Dec 8' },
      { value: A, label: 'Dec 1' },
      { value: '20261124-0930', label: 'Nov 24' },
    ])
  })
})

describe('byDay', () => {
  it('groups entries by their day and keeps undated ones last', () => {
    const rows = timeline(
      [
        event(0, '2026-12-01T10:00:00Z', null, null),
        event(1, '2026-12-01T11:00:00Z', null, null),
        event(2, '2026-12-02T10:00:00Z', null, null),
        event(3, '', null, null),
      ],
      [],
      'all'
    )

    expect(byDay(rows).map(([day, group]) => [day, ids(group)])).toEqual([
      ['2026-12-02', ['event-2']],
      ['2026-12-01', ['event-1', 'event-0']],
      [null, ['event-3']],
    ])
  })
})
