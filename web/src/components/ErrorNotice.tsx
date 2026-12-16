import { ApiError } from '../api.ts'
import styles from './Notice.module.scss'

export function ErrorNotice({ error }: { error: unknown }) {
  if (error instanceof ApiError && error.status === 503) {
    return (
      <p role="status" className={`${styles.notice} ${styles.info}`}>
        Die Daten wurden noch nicht synchronisiert. Bitte in ein paar Minuten erneut versuchen.
      </p>
    )
  }
  if (error instanceof ApiError && error.status === 404) {
    return (
      <p role="alert" className={`${styles.notice} ${styles.error}`}>
        Nicht gefunden.
      </p>
    )
  }
  return (
    <p role="alert" className={`${styles.notice} ${styles.error}`}>
      Daten konnten nicht geladen werden.
    </p>
  )
}

export function Loading() {
  return <p className={styles.loading}>Lädt…</p>
}
