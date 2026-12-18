import { useId, useMemo } from 'react'
import { Link, useSearchParams } from 'react-router'
import useSWR from 'swr'

import { seasonLabel } from '../selection.ts'
import { loadTeams, searchTeams } from '../teamSearch.ts'
import { ErrorNotice } from './ErrorNotice.tsx'
import { TeamLogo } from './TeamLogo.tsx'
import styles from './TeamSearch.module.scss'

const MAX_RESULTS = 30

// The query lives in the URL (?q=…), so going back from a team page restores
// the search.
export function TeamSearch() {
  const inputId = useId()
  const [params, setParams] = useSearchParams()
  const query = params.get('q') ?? ''
  const { data: teams, error } = useSWR('teams-search-index', loadTeams)

  const results = useMemo(() => (teams ? searchTeams(teams, query) : []), [teams, query])
  const multipleCountries = new Set(teams?.map((t) => t.country.code)).size > 1

  function setQuery(q: string) {
    setParams(q ? { q } : {}, { replace: true, preventScrollReset: true })
  }

  return (
    <div>
      <label htmlFor={inputId} className={styles.label}>
        Verein suchen
      </label>
      <input
        id={inputId}
        type="search"
        className={styles.input}
        placeholder="z. B. Bayern, BVB, Hertha …"
        autoComplete="off"
        spellCheck={false}
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />

      {error && <ErrorNotice error={error} />}

      {query.trim() && teams && (
        <>
          <p className={styles.count} role="status">
            {results.length === 0
              ? 'Kein Verein gefunden.'
              : results.length === 1
                ? '1 Verein'
                : `${results.length} Vereine`}
          </p>
          <ul className={styles.results}>
            {results.slice(0, MAX_RESULTS).map((t) => (
              <li key={`${t.country.code}/${t.name}`}>
                <Link to={t.href} className={styles.result}>
                  <TeamLogo key={t.iconUrl} url={t.iconUrl} className={styles.logo} />
                  <span className={styles.text}>
                    <span className={styles.name}>{t.name}</span>
                    <span className={styles.meta}>
                      {multipleCountries && `${t.country.name} · `}
                      {t.leagueName}
                      {!t.isCurrent && ` · zuletzt ${seasonLabel(t.season)}`}
                    </span>
                  </span>
                </Link>
              </li>
            ))}
          </ul>
          {results.length > MAX_RESULTS && (
            <p className={styles.count}>
              {results.length - MAX_RESULTS} weitere Treffer – Suche verfeinern, um sie zu sehen.
            </p>
          )}
        </>
      )}
    </div>
  )
}
