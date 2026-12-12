import { Fragment, type ReactNode } from 'react'
import { Link } from 'react-router'
import type { Phase, Request, Way } from '../../api/types.gen.ts'
import { ASK, PHASE, STEP_NAME } from '../../lib/vocabulary.ts'
import { type DecisionStatus, decisionStatus, sessionChosen, slackChosen } from '../../lib/ways.ts'
import { issuePath, sprintPath } from '../../lib/work.ts'
import { ExternalLink } from '../ExternalLink/ExternalLink.tsx'
import styles from './RequestContext.module.css'

interface Props {
  request: Request
  /** The ways the owner chose to talk with the factory; `null` while they are unknown. */
  ways: readonly Way[] | null
  /** A merge request can offer a preview: the product has a start command. */
  previewEnabled: boolean
  /** The phase of the issue the request holds, when its asking step is not recorded. */
  phase?: Phase | null
  /** Names the issue, for a request shown apart from its issue's row. */
  named?: boolean
  /** On decision material, the answer is the page's one action. */
  prominent?: boolean
}

/** Asks whose own words say what is asked; the others are fixed approvals named by their kind. */
const WORDED = new Set<Request['ask']>(['answer-question', 'resolve-stop', 'approve-recovery'])

function asked(r: Request): string {
  return WORDED.has(r.ask) && r.summary !== null ? r.summary : ASK[r.ask]
}

function pullNumber(url: string): string {
  return url.split('/').pop() ?? ''
}

function issueLinks(keys: readonly string[], sprint: string | null): ReactNode {
  return keys.map((k, i) => (
    <Fragment key={k}>
      {i > 0 && ', '}
      <Link to={issuePath(k, sprint)}>{k}</Link>
    </Fragment>
  ))
}

/** What waits on the answer: the work the request holds. */
function holds(r: Request, phase: Phase | null): ReactNode {
  if (r.issue === null) {
    switch (r.ask) {
      case 'approve-sprint-proposal':
        return r.proposed.length === 0 ? (
          'Approval starts the proposed sprint.'
        ) : (
          <>
            Approval starts this sprint:{' '}
            {r.proposed.map((p, i) => (
              <Fragment key={p.key}>
                {i > 0 && ', '}
                <code>{p.key}</code>
                {p.title !== null && ` ${p.title}`}
              </Fragment>
            ))}
            .
          </>
        )
      case 'close-sprint':
        return (
          <>
            Closing this sprint and proposing the next one wait for your answer.
            {r.sprint !== null && (
              <>
                {' '}
                <Link to={sprintPath(r.sprint)}>Key results and evidence</Link>
              </>
            )}
          </>
        )
      case 'merge-on-github':
      case 'approve-on-github':
        return 'The next sprint is proposed once they are merged.'
      default:
        return null
    }
  }
  let held = 'Its work waits.'
  if (r.askedBy !== null) {
    held = `${STEP_NAME[r.askedBy]} waits.`
  } else if (phase !== null) {
    held = `${PHASE[phase]} waits.`
  }
  return (
    <>
      {held}
      {r.direct.length > 0 && (
        <>
          {' '}
          Also waiting: {issueLinks(r.direct, r.sprint)} directly
          {r.indirect.length > 0 && <>, {issueLinks(r.indirect, r.sprint)} through them</>}.
        </>
      )}
    </>
  )
}

/** Answered in the conversation rather than on GitHub. */
type Conversation = Extract<DecisionStatus, { at: 'ways' }>

/** A merge or approval on GitHub: the pull request, and the ready message when Slack is chosen. */
function onGitHub(
  r: Request,
  pullRequest: string | null,
  ways: readonly Way[] | null,
  previewEnabled: boolean
): ReactNode[] {
  const action = r.ask === 'merge-on-github' ? 'Merge' : 'Approve'
  const out: ReactNode[] = []
  if (pullRequest !== null) {
    out.push(
      <ExternalLink key="pr" href={pullRequest} place="on GitHub">
        {`${action} #${pullNumber(pullRequest)} on GitHub`}
      </ExternalLink>
    )
  }
  if (r.readyMessage !== null && slackChosen(ways)) {
    out.push(
      <ExternalLink key="ready" href={r.readyMessage} place="in Slack">
        {previewEnabled ? 'Preview from Slack' : 'Ready message in Slack'}
      </ExternalLink>
    )
  }
  return out
}

/** Answered in the conversation: Slack's message, the session, or the message on its own. */
function inConversation(at: Conversation, prominent: boolean): ReactNode[] {
  const out: ReactNode[] = []
  if (at.unsent) {
    out.push(<span key="unsent">Not in Slack yet</span>)
  }
  if (at.answerAt !== null) {
    out.push(
      <ExternalLink
        key="slack"
        href={at.answerAt}
        place="in Slack"
        className={prominent ? styles['primary'] : undefined}
      >
        Answer in Slack
      </ExternalLink>
    )
  } else if (at.inSlack) {
    out.push(<span key="slack">Answer in Slack</span>)
  }
  if (at.inSession) {
    out.push(
      <span key="session">
        {out.length > 0 ? 'or in your coding agent session' : 'Answer in your coding agent session'}
      </span>
    )
  }
  if (at.message !== null) {
    out.push(
      <ExternalLink key="message" href={at.message} place="in Slack">
        Slack message
      </ExternalLink>
    )
  }
  return out
}

/** Where a merge approval's preview starts: its Slack message, or the session. */
function previews(at: Conversation, ways: readonly Way[] | null): ReactNode[] {
  const out: ReactNode[] = []
  if (at.answerAt !== null) {
    out.push(
      <ExternalLink key="preview" href={at.answerAt} place="in Slack">
        Preview from Slack
      </ExternalLink>
    )
  }
  if (sessionChosen(ways)) {
    out.push(<span key="preview-session">Preview from your coding agent session</span>)
  }
  return out
}

/** Where the owner acts on the request, and where a preview starts when one is offered. */
function destinations(
  r: Request,
  ways: readonly Way[] | null,
  previewEnabled: boolean,
  prominent: boolean
): ReactNode[] {
  const at = decisionStatus(ways, r)
  if (at.at === 'github') {
    return onGitHub(r, at.pullRequest, ways, previewEnabled)
  }
  const preview = r.ask === 'approve-merge' && previewEnabled ? previews(at, ways) : []
  return [...inConversation(at, prominent), ...preview]
}

/**
 * One request waiting on the owner: what is asked, what waits on the answer, and where to answer.
 * The dashboard answers nothing itself: every action opens where the owner takes it.
 */
export function RequestContext({
  request,
  ways,
  previewEnabled,
  phase = null,
  named = false,
  prominent = false,
}: Props) {
  const held = holds(request, phase)
  const where = destinations(request, ways, previewEnabled, prominent)
  return (
    <div className={styles['request']}>
      {named && (
        <p className={styles['who']}>
          {request.issue === null ? (
            request.title
          ) : (
            <Link to={issuePath(request.issue, request.sprint)}>
              <code>{request.issue}</code> {request.title}
            </Link>
          )}
        </p>
      )}
      <p className={styles['ask']}>
        <b>{asked(request)}</b>
        {held !== null && <span className={styles['held']}> {held}</span>}
      </p>
      {where.length > 0 && <p className={styles['actions']}>{where}</p>}
    </div>
  )
}
