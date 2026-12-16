// The owner journey's sprint, as the server answers it: the golden states compare its work, its
// requests and a pause, and follow a key worked in two sprints to each run's own record.

import type { EndedSprint, IssueDetail, IssueRow, Overview, Spend } from '../api/types.gen.ts'
import { inReview } from './issue.ts'
import { request, row, working } from './overview.ts'

/** The browser's clock: GH-208's review has run 2 h 6 min, its current run 6 min. */
export const JOURNEY_NOW = new Date('2026-12-12T12:06:00Z')
export const JOURNEY_SPRINT = '20261212-0800'
export const EARLIER_SPRINT = '20261201-0800'

const SLACK = 'https://acme.slack.test/archives/C0F4'
const GITHUB = 'https://github.com/acme/billing'

export const QUESTION_MESSAGE = `${SLACK}/p1765500001`
export const READY_MESSAGE = `${SLACK}/p1765500099`
export const PULL_57 = `${GITHUB}/pull/57`

const spend = (launches: number, costUsd: number, pending = 0, uncosted = 0): Spend => ({
  launches,
  costUsd,
  pending,
  uncosted,
})

const GH208_ROW: IssueRow = row(
  'GH-208',
  'Invoices keep the default rate when a customer has none',
  { phase: 'review', activity: 'reviews-running', since: '2026-12-12T12:00:00Z' },
  {
    pullRequest: PULL_57,
    phaseStartedAt: '2026-12-12T10:00:00Z',
    runningSince: '2026-12-12T12:00:00Z',
    repetition: [{ step: 'code-review', task: null, earlierPlan: false, round: 3, corrections: 2 }],
    spend: spend(7, 1.85, 1, 1),
  }
)

const issues: IssueRow[] = [
  row(
    'GH-202',
    'Invoice numbers restart each year',
    { section: 'done', ended: 'merged', endedAt: '2026-12-12T10:40:00Z' },
    {
      pullRequest: `${GITHUB}/pull/52`,
      spend: spend(4, 2.31),
    }
  ),
  row(
    'GH-203',
    'Import customer rates from the old system',
    { section: 'done', ended: 'closed', endedAt: '2026-12-12T09:10:00Z' },
    { endingReason: 'The importer already reads every rate.', spend: spend(1, 0.12) }
  ),
  row(
    'GH-204',
    'Remind customers of overdue invoices',
    { section: 'you', phase: 'design' },
    { phaseStartedAt: '2026-12-12T09:51:00Z', spend: spend(2, 0, 0, 2) }
  ),
  row(
    'GH-205',
    'Show tax per line on the invoice',
    {
      phase: 'build',
      activity: 'implementing',
      task: { number: 2, of: 3 },
      since: '2026-12-12T11:50:00Z',
    },
    {
      phaseStartedAt: '2026-12-12T08:30:00Z',
      runningSince: '2026-12-12T11:50:00Z',
      repetition: [
        { step: 'test-review', task: null, earlierPlan: true, round: 2, corrections: 1 },
        { step: 'test-review', task: 2, earlierPlan: false, round: 2, corrections: 1 },
      ],
      spend: spend(3, 1.2, 1),
    }
  ),
  row('GH-206', 'Send the reminder by email', {
    section: 'waiting-to-start',
    wait: { reason: 'after', keys: ['GH-204'], lost: null },
  }),
  row('GH-207', 'Stop reminders once an invoice is paid', {
    section: 'waiting-to-start',
    wait: { reason: 'after', keys: ['GH-206'], lost: null },
  }),
  GH208_ROW,
]

const sprint = {
  id: JOURNEY_SPRINT,
  purpose: 'Customers get invoices they can trust without asking support.',
  startedAt: '2026-12-12T08:00:00Z',
  done: 2,
  total: 7,
  spend: spend(17, 5.48, 2, 3),
}

/** Golden state 1: the sprint at work, nothing waiting on the owner. */
export const catchUp: Overview = {
  ...working,
  goal: 'Small firms bill their customers correctly without a bookkeeper.',
  tracker: 'github',
  sprint,
  decisions: [],
  issues: issues.map((i) =>
    i.now.section === 'you'
      ? { ...i, now: { ...i.now, section: 'in-progress', activity: 'writing-the-design' } }
      : i
  ),
  ways: ['slack'],
}

/** GH-204's question: what it asks, and the issues waiting on it directly and through them. */
export const GH204_QUESTION = request('answer-question', 'Remind customers of overdue invoices', {
  issue: 'GH-204',
  sprint: JOURNEY_SPRINT,
  summary: 'Should the reminder go to the billing contact or to the account owner?',
  askedBy: 'design',
  direct: ['GH-206'],
  indirect: ['GH-207'],
  link: QUESTION_MESSAGE,
  delivered: true,
})

/**
 * Golden state 2: a question, an older one, a merge, a proposal and the review wait together. The
 * older question is GH-204's own, left open by its run in the earlier sprint, so only its sprint
 * keeps it off the row of GH-204's run in this one.
 */
export const requests: Overview = {
  ...catchUp,
  issues,
  decisions: [
    GH204_QUESTION,
    request('answer-question', 'Remind customers of overdue invoices', {
      issue: 'GH-204',
      sprint: EARLIER_SPRINT,
      summary: 'Should a reminder add a late fee?',
      askedBy: 'requirements',
      delivered: false,
    }),
    request('merge-on-github', GH208_ROW.title, {
      issue: 'GH-208',
      sprint: JOURNEY_SPRINT,
      link: PULL_57,
      delivered: true,
      readyMessage: READY_MESSAGE,
    }),
    request('approve-sprint-proposal', 'Next sprint: payment links', {
      link: `${SLACK}/p1765500300`,
      delivered: true,
      proposed: [
        { key: 'GH-210', title: 'Pay an invoice from its email' },
        { key: 'GH-211', title: null },
      ],
    }),
    request('close-sprint', 'Sprint review', {
      sprint: JOURNEY_SPRINT,
      link: `${SLACK}/p1765500400`,
      delivered: true,
    }),
  ],
}

/** The same sprint stopped by an error with a remedy in Settings: work stays where it was. */
export const journeyPaused: Overview = {
  ...catchUp,
  status: {
    ...catchUp.status,
    state: 'paused',
    reason: 'Claude Code needs you to sign in: run claude once on this computer',
  },
  // As the server answers it: a held row keeps its phase time and loses its run clock.
  issues: catchUp.issues.map((i) =>
    i.now.section === 'in-progress'
      ? { ...i, runningSince: null, now: { ...i.now, onHold: true } }
      : i
  ),
}

/** GH-208 at work in the running sprint, its first run kept from an earlier sprint. */
export const GH208_LIVE: IssueDetail = {
  ...inReview,
  key: 'GH-208',
  sprint: JOURNEY_SPRINT,
  begunAt: '2026-12-12T08:04:00Z',
  title: GH208_ROW.title,
  tracker: `${GITHUB}/issues/208`,
  pullRequest: PULL_57,
  now: { ...inReview.now, since: '2026-12-12T12:00:00Z' },
  outcome: 'A customer without a rate of their own is billed at the default rate.',
  nonGoals: ['Changing the default rate', 'Rates per invoice line'],
  path: [
    {
      phase: 'requirements',
      state: 'done',
      startedAt: '2026-12-12T08:05:00Z',
      endedAt: '2026-12-12T08:20:00Z',
    },
    {
      phase: 'design',
      state: 'done',
      startedAt: '2026-12-12T08:20:00Z',
      endedAt: '2026-12-12T08:55:00Z',
    },
    {
      phase: 'build',
      state: 'done',
      startedAt: '2026-12-12T08:55:00Z',
      endedAt: '2026-12-12T09:58:00Z',
    },
    { phase: 'review', state: 'now', startedAt: '2026-12-12T10:00:00Z', endedAt: null },
    { phase: 'merge', state: 'ahead', startedAt: null, endedAt: null },
  ],
  answers: [
    {
      question: 'Approve the requirements?',
      kind: 'approve',
      text: null,
      at: '2026-12-12T08:20:00Z',
      via: 'slack',
    },
  ],
  documents: ['docs/design/default-rate-design.md'],
  findings: [
    {
      source: { kind: 'review', review: 'code-review', round: 1 },
      text: 'Missing customer rates lost the default.',
      disposition: 'apply',
      answer: 'Restored the fallback.',
    },
    {
      source: { kind: 'review', review: 'code-review', round: 2 },
      text: 'Zero rates also used the default.',
      disposition: 'apply',
      answer: 'Limited the fallback to missing values and added a test.',
    },
  ],
}

/** GH-208's first run, which ended without merging in the earlier sprint. */
export const GH208_EARLIER: IssueDetail = {
  ...GH208_LIVE,
  sprint: EARLIER_SPRINT,
  live: false,
  begunAt: '2026-12-01T09:00:00Z',
  pullRequest: `${GITHUB}/pull/49`,
  outcome: 'Invoices use a rate for every customer.',
  nonGoals: [],
  now: {
    ...inReview.now,
    section: 'done',
    phase: null,
    activity: null,
    next: null,
    since: null,
    ended: 'dropped',
    endedAt: '2026-12-02T15:30:00Z',
  },
  endingReason: 'The rates belong to the importer, which GH-203 replaces.',
  path: [
    {
      phase: 'requirements',
      state: 'done',
      startedAt: '2026-12-01T09:05:00Z',
      endedAt: '2026-12-01T09:40:00Z',
    },
    {
      phase: 'build',
      state: 'done',
      startedAt: '2026-12-01T10:00:00Z',
      endedAt: '2026-12-02T15:30:00Z',
    },
  ],
  answers: [
    {
      question: 'Drop this issue?',
      kind: 'reply',
      text: 'Yes, the importer covers it.',
      at: '2026-12-02T15:20:00Z',
      via: 'mcp',
    },
  ],
  documents: ['docs/prd/customer-rates-prd.md'],
  findings: [],
}

/** The key results the running sprint's plan wrote, in its order. */
export const JOURNEY_KEY_RESULTS = [
  'A customer is billed at the right rate whether or not they have one of their own.',
  'Invoice numbers restart each year without a gap.',
  'An overdue invoice gets a reminder without anyone writing it.',
]

/** The running sprint as its record reads before its review: key results as written. */
export const JOURNEY_RECORD: EndedSprint = {
  id: JOURNEY_SPRINT,
  purpose: sprint.purpose,
  startedAt: sprint.startedAt,
  endedAt: null,
  planned: JOURNEY_KEY_RESULTS,
  reviewed: false,
  keyResults: [],
  agreements: [],
  agreementState: 'unknown',
  issues: [
    { key: 'GH-202', title: 'Invoice numbers restart each year', ending: 'merged' },
    { key: 'GH-203', title: 'Import customer rates from the old system', ending: 'closed' },
  ],
  launches: 17,
  costUsd: 5.48,
  pending: 2,
  uncosted: 3,
}

/**
 * The same sprint with its review waiting on the owner: two written key results judged, the
 * third not, and a proposed change to the common working agreement.
 */
export const JOURNEY_AT_REVIEW: EndedSprint = {
  ...JOURNEY_RECORD,
  reviewed: true,
  keyResults: [
    {
      text: JOURNEY_KEY_RESULTS[1] ?? '',
      met: false,
      evidence: 'GH-202 merged, but the January 1 test still runs in local time.',
    },
    {
      text: JOURNEY_KEY_RESULTS[0] ?? '',
      met: true,
      evidence: 'In the GH-208 tests a customer without a rate was billed at the default rate.',
    },
  ],
  agreements: ['common.md'],
  agreementState: 'proposed',
  pending: 0,
}

/** The sprint as the overview reads it while its review waits on the owner: every issue settled. */
export const journeyAtReview: Overview = {
  ...catchUp,
  status: { ...catchUp.status, state: 'review-with-owner' },
  issues: catchUp.issues.map((i) =>
    i.now.ended !== null
      ? i
      : {
          ...i,
          runningSince: null,
          phaseStartedAt: null,
          now: {
            ...i.now,
            section: 'done',
            phase: null,
            activity: null,
            ended: 'held',
            endedAt: '2026-12-13T09:00:00Z',
          },
        }
  ),
  decisions: requests.decisions.filter((d) => d.ask === 'close-sprint'),
}

/** The earlier sprint, reviewed and ended, its agreement change applied. */
export const EARLIER_RECORD: EndedSprint = {
  id: EARLIER_SPRINT,
  purpose: 'Invoices are numbered and laid out the way accountants accept them.',
  startedAt: '2026-12-01T12:00:00Z',
  endedAt: '2026-12-08T12:00:00Z',
  planned: [
    "Invoice numbers follow the accountant's format.",
    "Every invoice PDF passes the accountant's import.",
  ],
  reviewed: true,
  keyResults: [
    {
      text: "Invoice numbers follow the accountant's format.",
      met: true,
      evidence: "GH-201 passed the format checks against the accountant's examples.",
    },
    {
      text: "Every invoice PDF passes the accountant's import.",
      met: false,
      evidence: 'GH-208 ended without merging before the import test ran.',
    },
  ],
  agreements: ['executor.md'],
  agreementState: 'applied',
  issues: [
    { key: 'GH-201', title: 'Number invoices the accountant way', ending: 'merged' },
    { key: 'GH-208', title: GH208_EARLIER.title, ending: 'dropped' },
  ],
  launches: 9,
  costUsd: 22.1,
  pending: 0,
  uncosted: 2,
}
