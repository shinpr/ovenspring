import type { SlackPlace } from '../api/types.gen.ts'

/**
 * How the owner resumes the factory in Slack, to follow "Resume": in a channel the command follows
 * the bot's mention; in a direct message every message is to the app, so it needs none.
 */
export function ResumeInSlack({ mention, place }: { mention: string; place: SlackPlace | null }) {
  return place === 'direct-message' ? (
    <>
      with <kbd>!resume</kbd> in your direct message with {mention}
    </>
  ) : (
    <>
      with <kbd>@{mention} !resume</kbd> in Slack
    </>
  )
}
