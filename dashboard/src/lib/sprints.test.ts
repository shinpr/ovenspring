import { describe, expect, it } from 'vitest'
import { keyResultLines } from './sprints.ts'

const REMINDER = 'An overdue invoice gets a reminder without anyone writing it.'
const CARD = 'A customer can pay an invoice by card from the invoice itself.'

describe('keyResultLines', () => {
  it('pairs each written key result with the judgment given under its words', () => {
    const met = { text: CARD, met: true, evidence: 'Paid in the checkout test.' }
    const missed = { text: REMINDER, met: false, evidence: 'No reminder went out.' }

    expect(keyResultLines([REMINDER, CARD], [met, missed])).toEqual([
      { text: REMINDER, judgment: missed },
      { text: CARD, judgment: met },
    ])
  })

  it('leaves a written target the review did not judge without evidence, never borrowing by position', () => {
    const met = { text: CARD, met: true, evidence: 'Paid in the checkout test.' }

    expect(keyResultLines([REMINDER, CARD], [met])).toEqual([
      { text: REMINDER, judgment: null },
      { text: CARD, judgment: met },
    ])
  })

  it('keeps a judgment given under other words, after the written ones', () => {
    const reworded = { text: 'Reminders go out.', met: true, evidence: 'Sent in the job test.' }

    expect(keyResultLines([REMINDER], [reworded])).toEqual([
      { text: REMINDER, judgment: null },
      { text: 'Reminders go out.', judgment: reworded },
    ])
  })
})
