// Where a link may lead out of the dashboard: only to a web page.

/**
 * `href` when it leads to an HTTP(S) page; `null` for any other scheme or text. A path relative to
 * `base`, such as the dashboard's own log, is resolved against it; without a base only an absolute
 * address leads anywhere.
 */
export function outbound(href: string, base?: string): string | null {
  try {
    const url = new URL(href, base)
    return url.protocol === 'https:' || url.protocol === 'http:' ? href : null
  } catch {
    return null
  }
}
