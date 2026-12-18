import { fetcher } from './api.ts'
import type { League, SeasonMeta, TableResponse, TableRow } from './api.ts'
import { defaultSeason } from './selection.ts'

// Team pages are addressed by a slug of the team name, e.g. "/de/1-fc-koeln".
// The URL carries neither league nor season, so the team page searches the
// country's tables for a team whose name produces that slug (findTeam).

const REPLACEMENTS: Record<string, string> = { ä: 'ae', ö: 'oe', ü: 'ue', ß: 'ss' }

export function teamSlug(name: string): string {
  return name
    .toLowerCase()
    .replace(/[äöüß]/g, (c) => REPLACEMENTS[c])
    .normalize('NFKD')
    .replace(/[\u0300-\u036f]/g, '') // remaining diacritics (é -> e)
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
}

export function teamPath(country: string, teamName: string): string {
  return `/${country}/${teamSlug(teamName)}`
}

export interface FoundTeam {
  row: TableRow
  league: League
  season: number
}

type Candidate = { league: League; season: SeasonMeta }

async function searchIn(country: string, slug: string, candidates: Candidate[]): Promise<FoundTeam | null> {
  const tables = await Promise.all(
    candidates.map((c) =>
      fetcher<TableResponse>(`/api/tables/${country}/${c.league.shortcut}/${c.season.season}`),
    ),
  )
  for (const [i, t] of tables.entries()) {
    const row = t.table.find((r) => teamSlug(r.teamName) === slug)
    if (row) return { row, league: candidates[i].league, season: candidates[i].season.season }
  }
  return null
}

/** Finds the team in the country's leagues: first in each league's default
 *  (current) season, then in older seasons, newest first. Leagues are checked
 *  in API order (top league first), so a team that played in several leagues
 *  in the same season is attributed to the higher one. */
export async function findTeam(country: string, slug: string): Promise<FoundTeam | null> {
  const leagues = await fetcher<League[]>(`/api/leagues/${country}`)
  const seasonLists = await Promise.all(
    leagues.map((l) => fetcher<SeasonMeta[]>(`/api/seasons/${country}/${l.shortcut}`)),
  )
  const all: Candidate[] = leagues.flatMap((league, i) =>
    seasonLists[i].filter((s) => s.matchdayCount > 0).map((season) => ({ league, season })),
  )

  const current = leagues.flatMap((league, i) => {
    const season = defaultSeason(seasonLists[i])
    return season && season.matchdayCount > 0 ? [{ league, season }] : []
  })
  const found = await searchIn(country, slug, current)
  if (found) return found

  // Older seasons, one season year at a time (all leagues in parallel).
  const rest = all.filter((c) => !current.some((d) => d.league === c.league && d.season === c.season))
  const years = [...new Set(rest.map((c) => c.season.season))].sort((a, b) => b - a)
  for (const year of years) {
    const hit = await searchIn(country, slug, rest.filter((c) => c.season.season === year))
    if (hit) return hit
  }
  return null
}
