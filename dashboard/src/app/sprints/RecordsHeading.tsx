import { Link } from 'react-router'
import appStyles from '../App.module.css'
import styles from './Sprints.module.css'

/** Records' heading and its two views, the one shown marked. */
export function RecordsHeading({ view }: { view: 'sprints' | 'events' }) {
  return (
    <div className={styles['line']}>
      <h1 className={appStyles['title']}>Records</h1>
      <nav className={styles['tabs']} aria-label="Records">
        <Link to="/sprints" aria-current={view === 'sprints' ? 'page' : undefined}>
          Sprints
        </Link>
        <Link to="/events" aria-current={view === 'events' ? 'page' : undefined}>
          Events and runs
        </Link>
      </nav>
    </div>
  )
}
