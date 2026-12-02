import { describe, expect, it } from 'vitest'
import { clockOn, dayHeading, duration, seconds, when } from './time.ts'

describe('duration', () => {
  const now = new Date('2026-11-21T12:00:00Z')
  it('counts whole minutes from one, then hours and the minutes left', () => {
    expect(duration('2026-11-21T11:59:50Z', now)).toBe('1 min')
    expect(duration('2026-11-21T11:54:00Z', now)).toBe('6 min')
    expect(duration('2026-11-21T11:00:00Z', now)).toBe('1 h')
    expect(duration('2026-11-21T09:55:00Z', now)).toBe('2 h 5 min')
  })
})

describe('seconds', () => {
  it('counts seconds under a minute, then minutes and the seconds left', () => {
    expect(seconds(45)).toBe('45 s')
    expect(seconds(72)).toBe('1 min 12 s')
    expect(seconds(120)).toBe('2 min')
  })
})

describe('dayHeading', () => {
  const now = new Date('2026-11-27T12:00:00')
  it('names today and yesterday, then the date, with the year when it is another', () => {
    expect(dayHeading('2026-11-27T12:00:00', now)).toBe('Today, Nov 27')
    expect(dayHeading('2026-11-26T12:00:00', now)).toBe('Yesterday, Nov 26')
    expect(dayHeading('2026-11-25T12:00:00', now)).toBe('Nov 25')
    expect(dayHeading('2025-12-30T12:00:00', now)).toBe('Dec 30, 2025')
  })
})

describe('clockOn', () => {
  it('gives the clock on the same day and the date and clock on another', () => {
    expect(clockOn('2026-11-27T12:10:00', '2026-11-27T11:00:00')).toBe('12:10')
    expect(when('2026-11-25T12:10:00', new Date('2026-11-27T11:00:00'))).toBe('Nov 25, 12:10')
  })
})
