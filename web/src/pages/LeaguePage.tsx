import { Link, useParams, useSearchParams } from 'react-router'
import useSWR from 'swr'

import type { League, SeasonMeta, TableResponse } from '../api.ts'
import { ErrorNotice, Loading } from '../components/ErrorNotice.tsx'
import { LeagueTable } from '../components/LeagueTable.tsx'
import notice from '../components/Notice.module.scss'
import { defaultMatchday, defaultSeason, seasonLabel } from '../selection.ts'
import styles from './LeaguePage.module.scss'

// "/:country/:league?season=2025&matchday=12" — season and matchday live in
// the query string so links are shareable (REBUILD-PLAN §7).

export function LeaguePage() {
  const { country = '', league = '' } = useParams()
  const [params, setParams] = useSearchParams()

  const leagues = useSWR<League[]>(`/api/leagues/${country}`)
  const seasons = useSWR<SeasonMeta[]>(`/api/seasons/${country}/${league}`)
  const leagueInfo = leagues.data?.find((l) => l.shortcut === league)
  const leagueName = leagueInfo?.name ?? league

  const list = seasons.data ?? []
  const requestedSeason = Number(params.get('season'))
  const season = list.find((s) => s.season === requestedSeason) ?? defaultSeason(list)

  const requestedMatchday = Number(params.get('matchday'))
  const matchday =
    season && Number.isInteger(requestedMatchday) && requestedMatchday >= 1 && requestedMatchday <= season.matchdayCount
      ? requestedMatchday
      : season
        ? defaultMatchday(season)
        : undefined

  const table = useSWR<TableResponse>(
    season && matchday && season.matchdayCount > 0
      ? `/api/tables/${country}/${league}/${season.season}/${matchday}`
      : null,
  )

  const select = (next: { season?: number; matchday?: number }) => {
    const p = new URLSearchParams()
    if (next.season !== undefined) p.set('season', String(next.season))
    if (next.matchday !== undefined) p.set('matchday', String(next.matchday))
    setParams(p)
  }

  return (
    <>
      <nav className={styles.breadcrumb}>
        <Link to="/">Ligen</Link> <span aria-hidden="true">/</span> {leagueName}
      </nav>

      <div className={styles.hero}>
        {leagueInfo && (
          <span className={styles.logoTile}>
            <img src={leagueInfo.logoUrl} alt="" className={styles.logo} />
          </span>
        )}
        <div>
          <h1 className={styles.title}>{leagueName}</h1>
          {season && <p className={styles.subtitle}>Tabelle · Saison {seasonLabel(season.season)}</p>}
        </div>
      </div>

      {seasons.error && <ErrorNotice error={seasons.error} />}
      {!seasons.data && !seasons.error && <Loading />}
      {seasons.data && list.length === 0 && <p className={notice.notice}>Noch keine Saisons verfügbar.</p>}

      {season && (
        <form className={styles.controls} onSubmit={(e) => e.preventDefault()}>
          <label className={styles.field}>
            <span className={styles.fieldLabel}>Saison</span>
            <select
              className={styles.select}
              value={season.season}
              onChange={(e) => {
                const s = list.find((x) => x.season === Number(e.target.value))
                select({ season: s?.season, matchday: s ? defaultMatchday(s) : undefined })
              }}
            >
              {[...list].reverse().map((s) => (
                <option key={s.season} value={s.season}>
                  {seasonLabel(s.season)}
                  {s.dataIncomplete ? ' (unvollständige Daten)' : ''}
                </option>
              ))}
            </select>
          </label>
          {season.matchdayCount > 0 && (
            <label className={styles.field}>
              <span className={styles.fieldLabel}>Spieltag</span>
              <select
                className={styles.select}
                value={matchday}
                onChange={(e) => select({ season: season.season, matchday: Number(e.target.value) })}
              >
                {Array.from({ length: season.matchdayCount }, (_, i) => i + 1).map((md) => (
                  <option key={md} value={md}>
                    {md}. Spieltag
                  </option>
                ))}
              </select>
            </label>
          )}
        </form>
      )}

      {season?.dataIncomplete && (
        <p role="note" className={`${notice.notice} ${notice.warning}`}>
          <strong>Unvollständige Daten:</strong> Der Datenquelle fehlen Ergebnisse dieser Saison, die Tabelle kann
          daher ungenau sein.
        </p>
      )}
      {season && season.matchdayCount === 0 && (
        <p className={notice.notice}>Für diese Saison gibt es noch keine Spiele.</p>
      )}

      {table.error && <ErrorNotice error={table.error} />}
      {season && season.matchdayCount > 0 && !table.data && !table.error && <Loading />}
      {table.data && (
        <LeagueTable
          rows={table.data.table}
          league={leagueInfo}
          caption={`${table.data.matchday}. Spieltag${
            table.data.matchdayIsFinished === false ? ' (noch nicht beendet)' : ''
          }`}
        />
      )}
    </>
  )
}
