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
  name: string
  shortName: string | null
  iconUrl: string | null
  league: string
  leagueName: string
  season: number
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
