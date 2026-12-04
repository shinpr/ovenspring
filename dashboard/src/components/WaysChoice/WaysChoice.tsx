import type { ReactNode } from 'react'
import type { Way } from '../../api/types.gen.ts'
import { WAYS } from '../../lib/ways.ts'
import { CheckGroup } from '../Choices/Choices.tsx'
import { ExternalLink } from '../ExternalLink/ExternalLink.tsx'
import styles from './WaysChoice.module.css'

/** Refused when neither way is chosen. */
export const NONE_CHOSEN = 'Choose Slack, your coding agent session, or both.'

const GUIDE_SECTION = 'Answering from your coding agent session'

interface Props {
  ways: readonly Way[]
  onChange: (ways: Way[]) => void
  /** What a checked Slack asks for, beneath it. */
  slack: ReactNode
  /** The version that runs, so the guide's steps match it; undefined while it is unknown. */
  version: string | undefined
  /** Where a heading above already names the choice. */
  legendHidden?: boolean
  error?: string | undefined
}

/** The guide's section on registering the session, for the version that runs. */
function GuideLink({ version }: { version: string | undefined }) {
  return version === undefined ? (
    GUIDE_SECTION
  ) : (
    <ExternalLink
      href={`https://github.com/shinpr/ovenspring/blob/v${version}/docs/GUIDE.md#answering-from-your-coding-agent-session`}
    >
      {GUIDE_SECTION}
    </ExternalLink>
  )
}

/** How the owner talks with the factory: Slack, their coding agent session, or both. */
export function WaysChoice({ ways, onChange, slack, version, legendHidden = false, error }: Props) {
  return (
    <CheckGroup
      legend="How you talk with the factory"
      legendHidden={legendHidden}
      hint="Choose one or both. Your decisions reach you in each, and you can answer in either."
      error={error}
      values={ways}
      options={[
        {
          value: 'slack',
          label: <b>Slack</b>,
          hint: 'Decisions arrive as messages you answer in place.',
          more: slack,
        },
        {
          value: 'session',
          label: <b>Your coding agent session</b>,
          hint: 'Read, answer and approve in your coding agent session. Its status line shows when the factory is waiting for you.',
          more: (
            <p className={styles['line']}>
              Register Oven Spring’s MCP server and status line in your CLI. See{' '}
              <GuideLink version={version} />.
            </p>
          ),
        },
      ]}
      // Kept in the order the options show, as the server stores them.
      onChange={(next) => onChange(WAYS.filter((w) => next.includes(w)))}
    />
  )
}
