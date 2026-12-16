import { Link, useParams, useSearchParams } from 'react-router'
import useSWR from 'swr'

import type { League, SeasonMeta, TableResponse } from '../api.ts'
import { ErrorNotice } from '../components/ErrorNotice.tsx'
import { LeagueTable } from '../components/LeagueTable.tsx'
import { defaultMatchday, defaultSeason, seasonLabel } from '../selection.ts'

// "/:country/:league?season=2025&matchday=12" — season and matchday live in
// the query string so links are shareable (REBUILD-PLAN §7).

export function LeaguePage() {
  const { country = '', league = '' } = useParams()
  const [params, setParams] = useSearchParams()

  const leagues = useSWR<League[]>(`/api/leagues/${country}`)
  const seasons = useSWR<SeasonMeta[]>(`/api/seasons/${country}/${league}`)
  const leagueName = leagues.data?.find((l) => l.shortcut === league)?.name ?? league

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
    <main>
      <p>
        <Link to="/">All leagues</Link>
      </p>
      <h1>{leagueName}</h1>

      {seasons.error && <ErrorNotice error={seasons.error} />}
      {!seasons.data && !seasons.error && <p>Loading…</p>}
      {seasons.data && list.length === 0 && <p>No seasons available yet.</p>}

      {season && (
        <form onSubmit={(e) => e.preventDefault()}>
          <label>
            Season{' '}
            <select
              value={season.season}
              onChange={(e) => {
                const s = list.find((x) => x.season === Number(e.target.value))
                select({ season: s?.season, matchday: s ? defaultMatchday(s) : undefined })
              }}
            >
              {[...list].reverse().map((s) => (
                <option key={s.season} value={s.season}>
                  {seasonLabel(s.season)}
                  {s.dataIncomplete ? ' (incomplete data)' : ''}
                </option>
              ))}
            </select>
          </label>{' '}
          {season.matchdayCount > 0 && (
            <label>
              Matchday{' '}
              <select
                value={matchday}
                onChange={(e) => select({ season: season.season, matchday: Number(e.target.value) })}
              >
                {Array.from({ length: season.matchdayCount }, (_, i) => i + 1).map((md) => (
                  <option key={md} value={md}>
                    {md}
                  </option>
                ))}
              </select>
            </label>
          )}
        </form>
      )}

      {season?.dataIncomplete && (
        <p role="note">
          <strong>Incomplete data:</strong> the data source does not have all results for this season, so this table
          may be inaccurate.
        </p>
      )}
      {season && season.matchdayCount === 0 && <p>This season has no matches yet.</p>}

      {table.error && <ErrorNotice error={table.error} />}
      {table.data && (
        <LeagueTable
          rows={table.data.table}
          caption={`${seasonLabel(table.data.season.season)}, matchday ${table.data.matchday}${
            table.data.matchdayIsFinished === false ? ' (not finished yet)' : ''
          }`}
        />
      )}
    </main>
  )
}
