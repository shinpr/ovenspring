// How the dashboard names the ways the owner chose to talk with the factory. Every line that says
// where something reaches the owner, or where they answer it, takes its words from here, so the
// lines agree with each other.

import type { Waiting, Way } from '../api/types.gen.ts'

/** The ways, in the order the owner sees and the server stores them. */
export const WAYS: readonly Way[] = ['slack', 'session']

/** A way or both, with its leading space; empty when no way is named. */
type Phrase<Both extends 'and' | 'or'> =
  | ' in Slack'
  | ' in your coding agent session'
  | ` in Slack ${Both} in your coding agent session`
  | ''

/** Where something reaches the owner, with its leading space; empty when no way is named. */
export type Reach = Phrase<'and'>

/** Where the owner answers, with its leading space; empty when no way is named. */
export type Answer = Phrase<'or'>

/** Whether Slack is one of the ways chosen; `false` while the ways are unknown. */
export function slackChosen(ways: readonly Way[] | null): boolean {
  return ways?.includes('slack') ?? false
}

/** Whether the coding agent session is one of the ways chosen; `false` while the ways are unknown. */
export function sessionChosen(ways: readonly Way[] | null): boolean {
  return ways?.includes('session') ?? false
}

function phrase<Both extends 'and' | 'or'>(ways: readonly Way[] | null, both: Both): Phrase<Both> {
  const slack = slackChosen(ways)
  const session = sessionChosen(ways)
  if (slack && session) {
    return ` in Slack ${both} in your coding agent session`
  }
  if (slack) {
    return ' in Slack'
  }
  return session ? ' in your coding agent session' : ''
}

/**
 * Where something reaches the owner, to follow "reaches you": " in Slack", " in your coding agent
 * session" or both, with its leading space. Empty while the ways are unknown (`null`, the
 * configuration cannot be used), so the sentence names no way.
 */
export function reach(ways: readonly Way[] | null): Reach {
  return phrase(ways, 'and')
}

/**
 * Where the owner answers, reads or is asked, to follow "answer": " in Slack", " in your coding
 * agent session" or " in Slack or in your coding agent session", with its leading space. Empty
 * while the ways are unknown, so the sentence names no way.
 */
export function answer(ways: readonly Way[] | null): Answer {
  return phrase(ways, 'or')
}

/**
 * Where a waiting decision is taken, from two things on their own: whether its Slack message has
 * a recorded link (whatever ways are chosen now, since a request keeps the message it was asked
 * in) and the ways chosen now (an answer in Slack counts only while Slack is chosen).
 */
export type DecisionStatus =
  | {
      /** Merge or approve on GitHub: the pull request, whatever the ways. */
      at: 'github'
      pullRequest: string | null
    }
  | {
      at: 'ways'
      /** The Slack message to answer at: Slack is chosen and its link is recorded. */
      answerAt: string | null
      /** Answered in Slack where no link leads: Slack is chosen and the message has no link. */
      inSlack: boolean
      inSession: boolean
      /** Slack is the only way, and its message has not been delivered yet. */
      unsent: boolean
      /** The recorded message, linked on its own because it is not where the owner answers. */
      message: string | null
    }

export function decisionStatus(ways: readonly Way[] | null, waiting: Waiting): DecisionStatus {
  if (waiting.ask === 'merge-on-github' || waiting.ask === 'approve-on-github') {
    return { at: 'github', pullRequest: waiting.link }
  }
  const slack = slackChosen(ways)
  const session = sessionChosen(ways)
  const delivered = waiting.delivered || waiting.link !== null
  return {
    at: 'ways',
    answerAt: slack ? waiting.link : null,
    inSlack: slack && delivered && waiting.link === null,
    inSession: session,
    unsent: slack && !session && !delivered,
    message: slack ? null : waiting.link,
  }
}

/** The ways a decision is answered in besides its message link, as `answer` names them. */
export function answeredIn(status: { inSlack: boolean; inSession: boolean }): Way[] {
  return WAYS.filter((way) => (way === 'slack' ? status.inSlack : status.inSession))
}
