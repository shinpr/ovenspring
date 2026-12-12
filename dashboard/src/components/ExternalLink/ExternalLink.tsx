import type { ReactNode } from 'react'
import { outbound } from '../../lib/outbound.ts'
import styles from './ExternalLink.module.css'

/**
 * A link that opens outside the dashboard, in a new tab, and says so. A destination that is not an
 * HTTP(S) page is no link: its words stay as text.
 */
export function ExternalLink({
  href,
  className,
  place,
  children,
}: {
  href: string
  className?: string | undefined
  /** Where it opens, for a screen reader ("in Slack"). */
  place?: string | undefined
  children: ReactNode
}) {
  const to = outbound(href, document.baseURI)
  if (to === null) {
    return <span className={className}>{children}</span>
  }
  return (
    <a href={to} target="_blank" rel="noopener" className={className}>
      {children}
      <span aria-hidden="true"> ↗</span>
      <span className={styles['sr']}>
        {place === undefined ? '' : ` ${place}`} (opens in a new tab)
      </span>
    </a>
  )
}
