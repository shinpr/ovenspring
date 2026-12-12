import { Link, useLocation } from 'react-router'
import { goalFrom } from '../../lib/origin.ts'
import styles from './GoalBand.module.css'

/** The product goal on every screen: the factory works toward it in everything it does. Setup's
 * last step sets it, so there always is one here. Rewriting it returns to the page it began on. */
export function GoalBand({ goal }: { goal: string }) {
  const location = useLocation()
  const state = { from: goalFrom(location) }
  return (
    <section className={styles['band']} aria-labelledby="product-goal">
      <div className={styles['inner']}>
        <span className={styles['label']} id="product-goal">
          Product goal
        </span>
        <Link className={styles['text']} to="/goal" state={state}>
          {goal}
        </Link>
        <Link className={styles['link']} to="/goal" state={state}>
          Rewrite
        </Link>
      </div>
    </section>
  )
}
