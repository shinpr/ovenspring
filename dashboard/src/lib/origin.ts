// Where rewriting the goal returns: the page it began on, with its record, task, tab and filters.

/** The parts of a location the goal's return keeps. */
interface Place {
  pathname: string
  search: string
  hash: string
  state?: unknown
}

const GOAL = '/goal'

/** Whether `path` is a page of the dashboard the goal editor may return to. */
function returnable(path: string): boolean {
  return path.startsWith('/') && !path.startsWith('//') && path.split(/[?#]/)[0] !== GOAL
}

/** The page the goal editor returns to: the one it was opened from, else Now. */
export function goalOrigin(state: unknown): string {
  const from =
    typeof state === 'object' && state !== null && 'from' in state ? state.from : undefined
  return typeof from === 'string' && returnable(from) ? from : '/'
}

/**
 * What a link to the goal editor carries from `place`: the page itself, or on the editor, the page
 * it was opened from, so a second Rewrite keeps the first one's return.
 */
export function goalFrom(place: Place): string {
  return place.pathname === GOAL
    ? goalOrigin(place.state)
    : `${place.pathname}${place.search}${place.hash}`
}
