import { type ReactNode, useId } from 'react'
import styles from './Part.module.css'

interface Props {
  title: string
  children: ReactNode
}

/** One titled group of a settings task, ruled off from the group before it. */
export function Part({ title, children }: Props) {
  const id = useId()
  return (
    <section className={styles['part']} aria-labelledby={id}>
      <h2 className={styles['title']} id={id}>
        {title}
      </h2>
      <div className={styles['stack']}>{children}</div>
    </section>
  )
}

/** Two fields side by side, stacked on a narrow screen. */
export function Pair({ children }: { children: ReactNode }) {
  return <div className={styles['pair']}>{children}</div>
}
