import { describe, expect, it } from 'vitest'
import type { LaunchRow, Repetition, Spend } from '../api/types.gen.ts'
import { runs } from '../fixtures/issue.ts'
import { issuePath, repetitionWords, spendOf, spendWords } from './work.ts'

const spend = (s: Partial<Spend>): Spend => ({
  launches: 0,
  costUsd: 0,
  pending: 0,
  uncosted: 0,
  ...s,
})

describe('spendOf', () => {
  const [first] = runs
  if (first === undefined) {
    throw new Error('the fixture runs are empty')
  }
  const run = (costUsd: number | null, endedAt: string | null): LaunchRow => ({
    ...first,
    costUsd,
    endedAt,
  })

  it('keeps running and ended runs without a price apart from the priced sum', () => {
    const spent = spendOf([
      run(0.5, '2026-12-12T10:00:00Z'),
      run(null, null),
      run(null, '2026-12-12T11:00:00Z'),
      run(null, '2026-12-12T12:00:00Z'),
    ])
    expect(spent).toEqual({ launches: 4, costUsd: 0.5, pending: 1, uncosted: 2 })
    expect(spendWords(spent)).toEqual({ amount: '$0.50', unpriced: '+ pending + unreported' })
  })
})

describe('spendWords', () => {
  it('reads a dash with no launch', () => {
    expect(spendWords(spend({}))).toEqual({ amount: '—', unpriced: null })
  })

  it('reads a real zero as an amount', () => {
    expect(spendWords(spend({ launches: 2 }))).toEqual({ amount: '$0.00', unpriced: null })
  })

  it('names pending and unreported prices beside the subtotal', () => {
    expect(spendWords(spend({ launches: 4, costUsd: 1.25, pending: 1, uncosted: 1 }))).toEqual({
      amount: '$1.25',
      unpriced: '+ pending + unreported',
    })
  })

  it('reads no amount when no launch reported a price', () => {
    expect(spendWords(spend({ launches: 1, pending: 1 }))).toEqual({
      amount: 'Pending',
      unpriced: null,
    })
    expect(spendWords(spend({ launches: 2, uncosted: 2 }))).toEqual({
      amount: 'Unreported',
      unpriced: null,
    })
  })
})

const series = (r: Partial<Repetition>): Repetition => ({
  step: 'code-review',
  task: null,
  earlierPlan: false,
  round: 1,
  corrections: 0,
  ...r,
})

describe('repetitionWords', () => {
  it('says nothing for a first round without corrections', () => {
    expect(repetitionWords([series({})])).toBeNull()
  })

  it('reads the round and the corrections before it', () => {
    expect(repetitionWords([series({ round: 3, corrections: 2 })])).toBe(
      'Round 3 after two corrections'
    )
  })

  it('reads only the round when corrections cannot be told', () => {
    expect(repetitionWords([series({ round: 2, corrections: null })])).toBe('Round 2')
  })

  it('names each check when several repeat', () => {
    expect(
      repetitionWords([
        series({ round: 2, corrections: 1 }),
        series({ step: 'test-review', task: 2, round: 2, corrections: 1 }),
      ])
    ).toBe(
      'Code review: round 2 after one correction · Test review of task 2: round 2 after one correction'
    )
  })
})

describe('repetitionWords of a test review', () => {
  it('names the earlier task whose review repeated, even when it is the only repeated check', () => {
    expect(
      repetitionWords([series({ step: 'test-review', task: 1, round: 2, corrections: 1 })])
    ).toBe('Test review of task 1: round 2 after one correction')
  })

  it('says the task is unknown when the records cannot tell it', () => {
    expect(
      repetitionWords([series({ step: 'test-review', task: null, round: 3, corrections: 2 })])
    ).toBe('Test review, task unknown: round 3 after two corrections')
  })

  it('says a review checked an earlier plan, even when it is the only repeated check', () => {
    expect(
      repetitionWords([
        series({ step: 'test-review', earlierPlan: true, round: 2, corrections: null }),
      ])
    ).toBe('Test review from an earlier plan: round 2')
  })

  it("tells an earlier plan's reviews from the current tasks and keeps a fresh first round hidden", () => {
    expect(
      repetitionWords([
        series({ step: 'test-review', earlierPlan: true, round: 2, corrections: 1 }),
        series({ step: 'test-review', earlierPlan: true, round: 3, corrections: 2 }),
        series({ step: 'test-review', task: 3, round: 1, corrections: 0 }),
      ])
    ).toBe(
      'Test review from an earlier plan: round 2 after one correction · Test review from an earlier plan: round 3 after two corrections'
    )
  })

  it('keeps earlier, numbered and unknown reviews apart', () => {
    expect(
      repetitionWords([
        series({ step: 'test-review', earlierPlan: true, round: 2, corrections: 1 }),
        series({ step: 'test-review', task: 2, round: 2, corrections: 1 }),
        series({ step: 'test-review', round: 2, corrections: 1 }),
      ])
    ).toBe(
      'Test review from an earlier plan: round 2 after one correction · Test review of task 2: round 2 after one correction · Test review, task unknown: round 2 after one correction'
    )
  })
})

describe('issuePath', () => {
  it('names the sprint of the run', () => {
    expect(issuePath('GH-204', '20261201-0800')).toBe('/issues/GH-204?sprint=20261201-0800')
    expect(issuePath('GH-204', null)).toBe('/issues/GH-204')
  })
})
