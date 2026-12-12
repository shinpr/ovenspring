// How a sprint's record reads: its key results against the review's judgments, where the sprint
// stands, and what became of the working-agreement changes its review proposed. Records and the
// sprint record share these words.

import type { EndedSprint, KeyResult, State } from '../api/types.gen.ts'
import { spendWords } from './work.ts'

/** A key result as the record lists it: its words, and the review's judgment when it gave one. */
export interface KeyResultLine {
  text: string
  judgment: KeyResult | null
}

/**
 * The written key results in the plan's order, each with the judgment the review gave under the
 * same words, then any judgment the review gave under other words. A written target the review
 * did not judge keeps no judgment: pairing by position could lend it another result's evidence.
 */
export function keyResultLines(
  planned: readonly string[],
  judged: readonly KeyResult[]
): KeyResultLine[] {
  const left = [...judged]
  const lines = planned.map((text) => {
    const at = left.findIndex((k) => k.text.trim() === text.trim())
    const [judgment] = at === -1 ? [null] : left.splice(at, 1)
    return { text, judgment: judgment ?? null }
  })
  return [...lines, ...left.map((k) => ({ text: k.text, judgment: k }))]
}

/** The current sprint's standing, by the factory's state. */
const CURRENT: Record<State, string> = {
  paused: 'Paused',
  prerequisites: 'Running',
  unreachable: 'Running',
  'settings-not-applied': 'Running',
  proposing: 'Running',
  'waiting-for-issues': 'Running',
  'proposal-with-owner': 'Running',
  'sprint-problem': 'Stopped while the lead handles it',
  'sprint-with-owner': 'Stopped, waiting for you',
  reviewing: 'Being reviewed',
  'review-with-owner': 'Review waiting for you',
  'applying-agreements': 'Applying agreements',
  working: 'Running',
}

/**
 * Where a sprint stands: reviewed or ended once it ended; the current sprint as the factory's
 * state says, `state` being `null` when the overview does not describe this sprint.
 */
export function sprintStatus(sprint: EndedSprint, state: State | null): string {
  if (sprint.endedAt !== null) {
    return sprint.reviewed ? 'Reviewed' : 'Ended'
  }
  return state === null ? 'Current' : CURRENT[state]
}

/** "1 of 2 key results met", only once the review judged them. */
export function metWords(sprint: EndedSprint): string | null {
  if (!sprint.reviewed) {
    return null
  }
  const met = sprint.keyResults.filter((k) => k.met).length
  return `${met} of ${sprint.keyResults.length} key results met`
}

/** What became of the working-agreement changes the review proposed. */
export function agreementWords(sprint: EndedSprint): string {
  const files = sprint.agreements.join(', ')
  switch (sprint.agreementState) {
    case 'none':
      return 'The review changes no working agreement.'
    case 'proposed':
      return `Proposed, not yet applied: ${files}.`
    case 'applied':
      return `Changed: ${files}.`
    case 'dropped':
      return `Proposed, then dropped without being applied: ${files}.`
    case 'unknown':
      return sprint.agreements.length === 0
        ? 'No record says whether the review changed the working agreements.'
        : `Proposed: ${files}. No record says whether they were applied.`
  }
}

/** A sprint's cost as Now words it: reported prices, and what has no price yet or will have none. */
export function sprintCost(sprint: EndedSprint): string {
  const spend = spendWords(sprint)
  if (spend.amount === '—') {
    return 'No runs'
  }
  return `Cost ${spend.amount}${spend.unpriced === null ? '' : ` ${spend.unpriced}`}`
}
