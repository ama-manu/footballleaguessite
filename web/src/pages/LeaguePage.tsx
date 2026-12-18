import { useId } from 'react'
import { useSearchParams } from 'react-router'
import useSWR from 'swr'

import type { League, SeasonMeta, TableResponse } from '../api.ts'
import { Dropdown } from '../components/Dropdown.tsx'
import { ErrorNotice, Loading } from '../components/ErrorNotice.tsx'
import { LeagueTable } from '../components/LeagueTable.tsx'
import { SeasonSelect } from '../components/SeasonSelect.tsx'
import notice from '../components/Notice.module.scss'
import { defaultMatchday, defaultSeason, seasonLabel } from '../selection.ts'
import { teamPath } from '../teams.ts'
import styles from './LeaguePage.module.scss'

// "/:country/:league?season=2025&matchday=12" (dispatched by CountryEntry) — season and matchday live in
// the query string so links are shareable (REBUILD-PLAN §7).

export function LeaguePage({ country, league }: { country: string; league: string }) {
  const [params, setParams] = useSearchParams()
  const seasonLabelId = useId()
  const matchdayLabelId = useId()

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
        {leagueName}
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
          <div className={`${styles.field} ${styles.dropdownField}`}>
            <span className={styles.fieldLabel} id={seasonLabelId}>
              Saison
            </span>
            <SeasonSelect
              className={styles.select}
              labelId={seasonLabelId}
              seasons={list}
              value={season.season}
              onChange={(next) => {
                const s = list.find((x) => x.season === next)
                select({ season: s?.season, matchday: s ? defaultMatchday(s) : undefined })
              }}
            />
          </div>
          {season.matchdayCount > 0 && (
            <div className={`${styles.field} ${styles.dropdownField}`}>
              <span className={styles.fieldLabel} id={matchdayLabelId}>
                Spieltag
              </span>
              <Dropdown
                className={styles.select}
                labelId={matchdayLabelId}
                items={Array.from({ length: season.matchdayCount }, (_, i) => ({
                  value: i + 1,
                  content: <span className={styles.matchdayNumber}>{i + 1}</span>,
                }))}
                value={matchday ?? 1}
                onChange={(md) => select({ season: season.season, matchday: md })}
              />
            </div>
          )}
          {/* Always rendered (hidden when not needed) so the table below never
              shifts when switching between complete and incomplete seasons. */}
          <p
            role="note"
            className={styles.warning}
            aria-hidden={!season.dataIncomplete}
            style={{ visibility: season.dataIncomplete ? 'visible' : 'hidden' }}
            title="Der Datenquelle fehlen Ergebnisse dieser Saison, die Tabelle kann daher ungenau sein."
          >
            <strong>Unvollständige Daten</strong> – Tabelle evtl. ungenau
          </p>
        </form>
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
          teamHref={(r) => teamPath(country, r.teamName)}
          caption={`${table.data.matchday}. Spieltag${
            table.data.matchdayIsFinished === false ? ' (noch nicht beendet)' : ''
          }`}
        />
      )}
    </>
  )
}
