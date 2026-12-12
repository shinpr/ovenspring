import { useState } from 'react'
import { Button } from '../Button/Button.tsx'
import styles from './RecordDownload.module.css'

interface Props {
  /** What the file holds, as its label names it: "GH-208", "sprint 20261209-0900". */
  name: string
  onDownload: () => Promise<void>
}

/** Every masked record of one issue or sprint as one JSONL file, in one action. */
export function RecordDownload({ name, onDownload }: Props) {
  const [preparing, setPreparing] = useState(false)
  const [failed, setFailed] = useState(false)
  const download = async (): Promise<void> => {
    setPreparing(true)
    setFailed(false)
    try {
      await onDownload()
    } catch {
      setFailed(true)
    } finally {
      setPreparing(false)
    }
  }
  return (
    <span className={styles['download']}>
      <Button
        variant="link"
        className={styles['action']}
        disabled={preparing}
        onClick={() => {
          download().catch(() => undefined)
        }}
      >
        Download {name} (.jsonl)
      </Button>
      <span className={failed ? styles['failed'] : styles['status']} role="status">
        {preparing && 'Preparing…'}
        {failed && 'The download failed. Try again.'}
      </span>
    </span>
  )
}
