import type { ReactNode } from 'react'
import { Link } from 'react-router'

import styles from './Layout.module.scss'

export function Layout({ children }: { children: ReactNode }) {
  return (
    <div className={styles.page}>
      <header className={styles.header}>
        <div className={styles.headerInner}>
          <Link to="/" className={styles.brand}>
            <span className={styles.brandMark} aria-hidden="true" />
            Fußball-Ligen
          </Link>
        </div>
      </header>
      <main className={styles.main}>{children}</main>
      <footer className={styles.footer}>
        <div className={styles.footerInner}>
          Daten: <a href="https://www.openligadb.de">OpenLigaDB</a>
        </div>
      </footer>
    </div>
  )
}
