import { useCallback, useEffect, useRef, useState } from 'react'
import { Navigate, Outlet, useLocation, useOutletContext } from 'react-router'
import { api } from '../api/client.ts'
import type { Overview, SetupState } from '../api/types.gen.ts'
import { type Polled, usePoll } from '../api/usePoll.ts'
import { AppHeader, type Area } from '../components/AppHeader/AppHeader.tsx'
import { GoalBand } from '../components/GoalBand/GoalBand.tsx'
import styles from './App.module.css'

export interface ShellContext {
  overview: Polled<Overview>
  setup: SetupState
  /** The version that runs, as the header shows it; undefined until it is known. */
  version: string | undefined
  /** Reads the setup state again, as after the setup is saved. */
  reloadSetup: () => Promise<void>
}

export function useShell(): ShellContext {
  return useOutletContext<ShellContext>()
}

/** The destination a page belongs to: Records holds the sprints and both timeline addresses. A
 * page reached from several (an issue, a run, the goal) belongs to none. */
function area(path: string): Area | undefined {
  if (path === '/') {
    return 'now'
  }
  if (['/sprints', '/events', '/activity'].some((p) => path.startsWith(p))) {
    return 'records'
  }
  return path.startsWith('/settings') ? 'settings' : undefined
}

/**
 * Names the browser tab after the page's title, whenever it shows or changes, and moves focus to
 * the page when another one opens, unless the page has placed it on one of its own controls.
 */
function usePage(page: HTMLElement | null, pathname: string): void {
  useEffect(() => {
    if (page === null) {
      return undefined
    }
    const name = (): void => {
      const title = page.querySelector('h1')?.textContent?.trim()
      document.title =
        title === undefined || title === '' ? 'Oven Spring' : `${title} · Oven Spring`
    }
    name()
    const observer = new MutationObserver(name)
    observer.observe(page, { subtree: true, childList: true, characterData: true })
    return (): void => observer.disconnect()
  }, [page])
  const shown = useRef(pathname)
  useEffect(() => {
    if (shown.current === pathname) {
      return
    }
    shown.current = pathname
    if (page !== null && !page.contains(document.activeElement)) {
      page.focus({ preventScroll: true })
    }
  }, [page, pathname])
}

export function Shell() {
  const [setup, setSetup] = useState<SetupState | undefined>()
  const [failed, setFailed] = useState(false)
  const overview = usePoll('overview', api.overview)
  const version = usePoll('version', api.version)
  const { pathname } = useLocation()
  const [main, setMain] = useState<HTMLElement | null>(null)
  usePage(main, pathname)

  const reloadSetup = useCallback(async (): Promise<void> => {
    try {
      setSetup(await api.setupState())
      setFailed(false)
    } catch {
      setFailed(true)
    }
  }, [])
  useEffect(() => {
    reloadSetup().catch(() => undefined)
  }, [reloadSetup])
  useEffect(() => {
    if (!failed) {
      return undefined
    }
    const timer = window.setTimeout(() => {
      reloadSetup().catch(() => undefined)
    }, 5000)
    return (): void => window.clearTimeout(timer)
  }, [failed, reloadSetup])

  if (setup !== undefined && setup.step !== 'done' && pathname !== '/setup') {
    return <Navigate to="/setup" replace />
  }
  const done = setup?.step === 'done'
  return (
    <>
      <AppHeader
        repository={setup?.repository}
        version={version.data}
        current={area(pathname)}
        navigation={done}
      />
      {done && pathname !== '/setup' && overview.data !== undefined && (
        <GoalBand goal={overview.data.goal} />
      )}
      <main className={styles['page']} ref={setMain} tabIndex={-1}>
        {failed && (
          <p className={styles['notice']} role="alert">
            The dashboard cannot reach the factory. Run <kbd>ovenspring start</kbd> in a terminal in
            this repository's folder.
          </p>
        )}
        {/* Once set up, Now's status says what the configuration stops; setup has no status. */}
        {!done && setup?.error != null && (
          <p className={styles['notice']} role="alert">
            The configuration cannot be used, so no work starts: {setup.error}
          </p>
        )}
        {setup !== undefined && (
          <Outlet
            context={
              {
                overview,
                setup,
                version: version.data?.running,
                reloadSetup,
              } satisfies ShellContext
            }
          />
        )}
      </main>
    </>
  )
}
