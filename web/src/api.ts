// Types + fetcher for the backend API (REBUILD-PLAN §6). All paths are
// relative: nginx (prod) and the Vite dev server proxy /api to the backend.

export interface Country {
  code: string
  name: string
}

export interface League {
  shortcut: string
  name: string
  topLeague: boolean
  size: number
  startYear: number
  /** Table zone sizes (number of positions), from the league config. */
  ucl: number
  uel: number
  uecl: number
  up: number
  relup: number
  reldown: number
  down: number
  logoUrl: string
  wordmarkUrl: string
}

export interface SeasonMeta {
  season: number
  isStarted: boolean
  isComplete: boolean
  dataIncomplete: boolean
  matchdayCount: number
  lastFinishedMatchday: number | null
  lastUpdate: string | null
  syncedAt: string
}

export interface TableRow {
  position: number
  positionChange: number | null
  teamId: number
  teamName: string
  shortName: string | null
  iconUrl: string | null
  played: number
  won: number
  drawn: number
  lost: number
  goalsFor: number
  goalsAgainst: number
  goalDifference: number
  points: number
  form: string
}

export interface TableResponse {
  league: string
  season: SeasonMeta
  matchday: number
  matchdayIsFinished: boolean | null
  currentMatchday: number | null
  table: TableRow[]
}

/** Entry of /api/teams/{country}: one per team name, with the league and
 *  season of the team's most recent appearance. */
export interface TeamSummary {
  teamId: number
  name: string
  shortName: string | null
  iconUrl: string | null
  league: string
  leagueName: string
  season: number
}

/** A team's row in the latest table of one season (/api/teams/{country}/{id}). */
export interface TeamSeason {
  league: string
  leagueName: string
  season: number
  matchdayCount: number
  isComplete: boolean
  dataIncomplete: boolean
  teamCount: number
  name: string
  shortName: string | null
  iconUrl: string | null
  position: number
  played: number
  won: number
  drawn: number
  lost: number
  goalsFor: number
  goalsAgainst: number
  goalDifference: number
  points: number
  form: string
}

/** The team's standing after one matchday. */
export interface TeamMatchday {
  league: string
  season: number
  matchday: number
  position: number
  played: number
  points: number
}

export interface TeamGoal {
  minute: number | null
  /** true = scored by the team, false = conceded. */
  scored: boolean
}

/** A match from the team's point of view. groupName without "Spieltag"
 *  marks relegation playoffs, which don't count for the table. */
export interface TeamMatch {
  matchId: number
  league: string
  season: number
  matchday: number
  groupName: string
  dateUtc: string | null
  home: boolean
  opponentId: number
  opponentName: string
  opponentShortName: string | null
  opponentIconUrl: string | null
  finished: boolean
  goalsFor: number | null
  goalsAgainst: number | null
  location: string | null
  viewers: number | null
  goals: TeamGoal[]
}

export interface TeamDetail {
  team: { teamId: number; name: string; shortName: string | null; iconUrl: string | null }
  /** Newest first. */
  seasons: TeamSeason[]
  matchdays: TeamMatchday[]
  /** Oldest first. */
  matches: TeamMatch[]
}

export class ApiError extends Error {
  status: number
  constructor(status: number, message: string) {
    super(message)
    this.status = status
  }
}

export async function fetcher<T>(url: string): Promise<T> {
  const res = await fetch(url)
  if (!res.ok) {
    let message = res.statusText
    try {
      const body = await res.json()
      if (typeof body?.error === 'string') message = body.error
    } catch {
      // non-JSON error body (e.g. nginx 502)
    }
    throw new ApiError(res.status, message)
  }
  return res.json() as Promise<T>
}
