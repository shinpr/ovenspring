import { describe, expect, it } from 'vitest'
import { goalFrom, goalOrigin } from './origin.ts'

describe('goalOrigin', () => {
  it('returns to the page the editor was opened from, with its query and fragment', () => {
    expect(goalOrigin({ from: '/events?sprint=20261209-0900&issue=GH-204' })).toBe(
      '/events?sprint=20261209-0900&issue=GH-204'
    )
    expect(goalOrigin({ from: '/sprints#sprint-20261209-0900' })).toBe(
      '/sprints#sprint-20261209-0900'
    )
  })

  it('returns to Now on direct entry, from the editor itself and for another site', () => {
    expect(goalOrigin(null)).toBe('/')
    expect(goalOrigin({ from: 42 })).toBe('/')
    expect(goalOrigin({ from: '/goal?x=1' })).toBe('/')
    expect(goalOrigin({ from: '//example.com/events' })).toBe('/')
    expect(goalOrigin({ from: 'https://example.com/' })).toBe('/')
  })
})

describe('goalFrom', () => {
  it('carries the page, or on the editor the page it was opened from', () => {
    expect(goalFrom({ pathname: '/settings/agents', search: '?role=reviewer', hash: '' })).toBe(
      '/settings/agents?role=reviewer'
    )
    expect(goalFrom({ pathname: '/goal', search: '', hash: '', state: { from: '/sprints' } })).toBe(
      '/sprints'
    )
  })
})
