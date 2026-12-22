import Markdown from 'markdown-to-jsx'
import { Fragment, type ReactNode } from 'react'
import { Link } from 'react-router'
import type { Cli, LaunchDetail, RoleConfig, Settings } from '../../api/types.gen.ts'
import { outbound } from '../../lib/outbound.ts'
import { futureRuns, type RunSetting, rolePath } from '../../lib/settings.ts'
import { dayAndClock } from '../../lib/time.ts'
import { CLI, ROLE, resultTone, runCost, runSentence, runTime } from '../../lib/vocabulary.ts'
import { ExternalLink } from '../ExternalLink/ExternalLink.tsx'
import styles from './RunPanel.module.css'

interface Props {
  /** The run once read; `null` when the records name no run by its id. */
  run: LaunchDetail | null | undefined
  now: Date
  /** Where the run's raw output is served. */
  logUrl: string
  /**
   * The settings saved now, to compare the run's role with what the run recorded; `null` when
   * they could not be read, `undefined` while they are read.
   */
  settings: Settings | null | undefined
}

/** The issue page of the run's own occurrence: its sprint, when the run recorded one. */
function issuePath(key: string, sprint: string | null): string {
  const occurrence = sprint === null ? '' : `?${new URLSearchParams({ sprint }).toString()}`
  return `/issues/${encodeURIComponent(key)}${occurrence}`
}

const defaultOf = (cli: Cli): string => `${CLI[cli]}'s default`

/**
 * A Markdown link an agent wrote: an absolute web address opens as an outside link; anything else,
 * a path into the dashboard included, stays text.
 */
function WrittenLink({ href, children }: { href?: string; children?: ReactNode }) {
  const to = href === undefined ? null : outbound(href)
  return to === null ? children : <ExternalLink href={to}>{children}</ExternalLink>
}

/** A Markdown image an agent wrote: its words, since opening the run loads nothing from outside. */
function WrittenImage({ alt }: { alt?: string }) {
  return <>{alt === undefined || alt === '' ? '[image]' : `[image: ${alt}]`}</>
}

/**
 * What an agent wrote, in Markdown. Raw HTML in it stays text, links lead only to web pages, and
 * images are named rather than loaded, since an agent wrote it.
 */
function Written({ text }: { text: string }) {
  return (
    <Markdown
      options={{
        disableParsingRawHTML: true,
        forceBlock: true,
        overrides: { a: WrittenLink, img: WrittenImage },
      }}
    >
      {text}
    </Markdown>
  )
}

function Said({ run }: { run: LaunchDetail }) {
  if (run.messages.length === 0) {
    return (
      <p className={styles['muted']}>
        {run.endedAt === null
          ? 'The agent has not said anything yet.'
          : 'The run ended before the agent said anything.'}
      </p>
    )
  }
  return (
    <ol className={styles['messages']}>
      {run.messages.map((m, i) => (
        // The messages only grow, in order, so a message's place is its identity.
        // biome-ignore lint/suspicious/noArrayIndexKey: see above
        <li key={i} className={styles['markdown']}>
          <Written text={m} />
        </li>
      ))}
    </ol>
  )
}

function Result({ run }: { run: LaunchDetail }) {
  if (run.endedAt === null) {
    return <p className={styles['lead']}>Running</p>
  }
  const result = runSentence(run).result ?? 'done'
  const tone = resultTone(run.result)
  return (
    <>
      <p className={`${styles['lead']} ${tone === 'muted' ? '' : styles[tone]}`}>
        {result.charAt(0).toUpperCase()}
        {result.slice(1)}
      </p>
      {run.failure !== null && (
        <p className={styles['why']}>
          {run.result === 'blocked' ? 'CLI error' : 'Why'}: {run.failure}
        </p>
      )}
    </>
  )
}

const SETTING: Record<RunSetting, string> = { cli: 'CLI', model: 'model', effort: 'effort' }
const NOW_NAMED: Record<RunSetting, string> = { cli: 'CLI', model: 'Model', effort: 'Effort' }

/** "CLI, model and effort". */
function listed(settings: readonly RunSetting[]): string {
  const names = settings.map((s) => SETTING[s])
  const last = names.pop()
  return names.length === 0 ? (last ?? '') : `${names.join(', ')} and ${last}`
}

/** How the role's future runs differ from this one, from the settings saved now. */
function Future({ run, saved }: { run: LaunchDetail; saved: RoleConfig }) {
  const { same, changed, defaultModel } = futureRuns(run, saved)
  return (
    <p className={styles['future']}>
      {same.length > 0 && `Same ${listed(same)}.`}
      {changed.map((change) => (
        <Fragment key={change.setting}>
          {' '}
          {NOW_NAMED[change.setting]} is now{' '}
          <b>{change.setting === 'cli' ? CLI[change.now] : (change.now ?? defaultOf(saved.cli))}</b>
          .
        </Fragment>
      ))}
      {defaultModel !== null && (
        <>
          {' '}
          Model is left to <b>{defaultOf(saved.cli)}</b>
          {defaultModel.ran === null
            ? ', as it was for this run.'
            : `, which may not be ${defaultModel.ran}.`}
        </>
      )}
    </p>
  )
}

/** One agent run as its page: what it was asked, what it said, how it ran and its role now. */
export function RunPanel({ run, now, logUrl, settings }: Props) {
  if (run === undefined) {
    return <p className={styles['muted']}>Reading the run…</p>
  }
  if (run === null) {
    return <p role="alert">No run is recorded at this address.</p>
  }
  const { who, what } = runSentence(run)
  const role = ROLE[run.role]
  return (
    <>
      <div className={styles['intro']}>
        {run.issue !== null && (
          <p className={styles['issue']}>
            <Link to={issuePath(run.issue, run.sprint)}>
              <code>{run.issue}</code>
              {run.issueTitle !== null && ` ${run.issueTitle}`}
            </Link>
          </p>
        )}
        <h1 className={styles['title']}>
          {who} {what}
        </h1>
        <Result run={run} />
      </div>
      <div className={styles['split']}>
        <section aria-labelledby="run-session">
          <h2 className={styles['rule']} id="run-session">
            Session
          </h2>
          <Said run={run} />
          <p className={styles['log']}>
            <ExternalLink href={logUrl}>Full log</ExternalLink>
            <span className={styles['muted']}>
              : everything {CLI[run.cli]} printed during the run.
            </span>
          </p>
        </section>
        <div className={styles['side']}>
          <section aria-labelledby="run-this">
            <h2 className={styles['rule']} id="run-this">
              {role} · This run
            </h2>
            <dl className={styles['config']}>
              <div>
                <dt>CLI</dt>
                <dd>{CLI[run.cli]}</dd>
              </div>
              <div>
                <dt>Model</dt>
                <dd>{run.model ?? defaultOf(run.cli)}</dd>
              </div>
              <div>
                <dt>Effort</dt>
                <dd>{run.effort ?? defaultOf(run.cli)}</dd>
              </div>
            </dl>
            <p className={styles['meta']}>
              {dayAndClock(run.startedAt)} · {runTime(run, now)} · {runCost(run)}
            </p>
          </section>
          <section aria-labelledby="run-future">
            <h2 className={styles['subheading']} id="run-future">
              {role} · Future runs
            </h2>
            {settings === undefined && <p className={styles['muted']}>Reading the settings…</p>}
            {settings === null && (
              <p className={styles['muted']}>
                The comparison with the current settings is unavailable: they could not be read.
              </p>
            )}
            {settings != null && <Future run={run} saved={settings.config.roles[run.role]} />}
            <p className={styles['edit']}>
              <Link to={rolePath('agents', run.role, run.id)}>
                Edit {role.toLowerCase()} settings<span aria-hidden="true"> →</span>
              </Link>
            </p>
          </section>
        </div>
      </div>
    </>
  )
}
