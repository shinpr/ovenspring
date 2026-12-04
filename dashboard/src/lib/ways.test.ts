import { describe, expect, it } from 'vitest'
import type { Waiting } from '../api/types.gen.ts'
import { answer, decisionStatus, reach } from './ways.ts'

describe('reach', () => {
  it.each([
    [['slack'], 'The proposal reaches you in Slack.'],
    [['session'], 'The proposal reaches you in your coding agent session.'],
    [['slack', 'session'], 'The proposal reaches you in Slack and in your coding agent session.'],
    [['session', 'slack'], 'The proposal reaches you in Slack and in your coding agent session.'],
    [null, 'The proposal reaches you.'],
  ] as const)('names %j as the sentence reads', (ways, sentence) => {
    expect(`The proposal reaches you${reach(ways)}.`).toBe(sentence)
  })
})

describe('answer', () => {
  it.each([
    [['slack'], 'The sprint goes on when you answer in Slack.'],
    [['session'], 'The sprint goes on when you answer in your coding agent session.'],
    [
      ['slack', 'session'],
      'The sprint goes on when you answer in Slack or in your coding agent session.',
    ],
    [null, 'The sprint goes on when you answer.'],
  ] as const)('names %j as the sentence reads', (ways, sentence) => {
    expect(`The sprint goes on when you answer${answer(ways)}.`).toBe(sentence)
  })
})

const MESSAGE = 'https://acme.slack.test/archives/C01/p1'
const PULL_REQUEST = 'https://github.com/acme/shop/pull/88'

function wait(link: string | null, delivered: boolean): Waiting {
  return { issue: 'ACME-142', ask: 'approve-prototype', title: 'Results page', link, delivered }
}
const linked = wait(MESSAGE, true)
const unlinked = wait(null, true)
const undelivered = wait(null, false)

describe('decisionStatus', () => {
  it.each([
    ['merge-on-github', ['session']],
    ['approve-on-github', ['slack']],
    ['merge-on-github', null],
  ] as const)('%s opens the pull request whatever the ways (%j)', (ask, ways) => {
    const waiting: Waiting = { issue: null, ask, title: 'x', link: PULL_REQUEST, delivered: false }
    expect(decisionStatus(ways, waiting)).toEqual({ at: 'github', pullRequest: PULL_REQUEST })
  })

  const none = { inSlack: false, inSession: false, unsent: false, message: null }
  it.each([
    ['Slack only, link recorded', ['slack'], linked, { ...none, answerAt: MESSAGE }],
    [
      'Slack only, delivered without a link',
      ['slack'],
      unlinked,
      { ...none, answerAt: null, inSlack: true },
    ],
    [
      'Slack only, not delivered',
      ['slack'],
      undelivered,
      { ...none, answerAt: null, unsent: true },
    ],
    [
      'both, link recorded',
      ['slack', 'session'],
      linked,
      { ...none, answerAt: MESSAGE, inSession: true },
    ],
    [
      'both, delivered without a link',
      ['slack', 'session'],
      unlinked,
      { ...none, answerAt: null, inSlack: true, inSession: true },
    ],
    [
      'both, not delivered',
      ['slack', 'session'],
      undelivered,
      { ...none, answerAt: null, inSession: true },
    ],
    [
      'session only, link recorded',
      ['session'],
      linked,
      { ...none, answerAt: null, inSession: true, message: MESSAGE },
    ],
    [
      'session only, delivered without a link',
      ['session'],
      unlinked,
      { ...none, answerAt: null, inSession: true },
    ],
    [
      'session only, not delivered',
      ['session'],
      undelivered,
      { ...none, answerAt: null, inSession: true },
    ],
    ['ways unknown, link recorded', null, linked, { ...none, answerAt: null, message: MESSAGE }],
    ['ways unknown, not delivered', null, undelivered, { ...none, answerAt: null }],
  ] as const)('%s', (_, ways, waiting, expected) => {
    expect(decisionStatus(ways, waiting)).toEqual({ at: 'ways', ...expected })
  })
})
