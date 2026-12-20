import type { TeamMatch, TeamMatchday, TeamSeason } from './api.ts'

// Team page statistics, derived from /api/teams/{country}/{id}. Everything
// here only reshapes stored data (matches, final scores, goal minutes).

export type Outcome = 'W' | 'D' | 'L'

/** Regular league match (relegation playoffs don't count for the table). */
export function isLeagueMatch(m: TeamMatch): boolean {
  return m.groupName.includes('Spieltag')
}

export function hasResult(m: TeamMatch): m is TeamMatch & { goalsFor: number; goalsAgainst: number } {
  return m.finished && m.goalsFor !== null && m.goalsAgainst !== null
}

export function outcome(m: TeamMatch): Outcome | null {
  if (!hasResult(m)) return null
  return m.goalsFor > m.goalsAgainst ? 'W' : m.goalsFor < m.goalsAgainst ? 'L' : 'D'
}

export interface TeamRecord {
  played: number
  won: number
  drawn: number
  lost: number
  goalsFor: number
  goalsAgainst: number
  points: number
}

export function emptyRecord(): TeamRecord {
  return { played: 0, won: 0, drawn: 0, lost: 0, goalsFor: 0, goalsAgainst: 0, points: 0 }
}

export function recordOf(matches: TeamMatch[]): TeamRecord {
  const r = emptyRecord()
  for (const m of matches) {
    if (!hasResult(m)) continue
    r.played++
    r.goalsFor += m.goalsFor
    r.goalsAgainst += m.goalsAgainst
    const o = outcome(m)
    if (o === 'W') {
      r.won++
      r.points += 3
    } else if (o === 'D') {
      r.drawn++
      r.points += 1
    } else r.lost++
  }
  return r
}

/** Sum of season table rows (all-time record). */
export function sumSeasons(seasons: TeamSeason[]): TeamRecord {
  const r = emptyRecord()
  for (const s of seasons) {
    r.played += s.played
    r.won += s.won
    r.drawn += s.drawn
    r.lost += s.lost
    r.goalsFor += s.goalsFor
    r.goalsAgainst += s.goalsAgainst
    r.points += s.points
  }
  return r
}

/** Position after each matchday of one season, up to the last matchday on
 *  which the team actually played (later tables just repeat the standings). */
export function positionTrack(all: TeamMatchday[], league: string, season: number): TeamMatchday[] {
  const track = all.filter((d) => d.league === league && d.season === season)
  let last = -1
  track.forEach((d, i) => {
    if (d.played > (i > 0 ? track[i - 1].played : 0)) last = i
  })
  return track.slice(0, last + 1)
}

export interface Highlights {
  biggestWin?: TeamMatch
  biggestLoss?: TeamMatch
  longestWinStreak: number
  longestUnbeaten: number
  longestWinless: number
  cleanSheets: number
  failedToScore: number
  homeViewersAvg?: number
  mostViewers?: TeamMatch
}

function margin(m: TeamMatch): number {
  return (m.goalsFor ?? 0) - (m.goalsAgainst ?? 0)
}

/** `matches` in chronological order. */
export function highlights(matches: TeamMatch[]): Highlights {
  const played = matches.filter(hasResult)
  const h: Highlights = {
    longestWinStreak: 0,
    longestUnbeaten: 0,
    longestWinless: 0,
    cleanSheets: 0,
    failedToScore: 0,
  }
  let win = 0
  let unbeaten = 0
  let winless = 0
  for (const m of played) {
    const o = outcome(m)
    win = o === 'W' ? win + 1 : 0
    unbeaten = o !== 'L' ? unbeaten + 1 : 0
    winless = o !== 'W' ? winless + 1 : 0
    h.longestWinStreak = Math.max(h.longestWinStreak, win)
    h.longestUnbeaten = Math.max(h.longestUnbeaten, unbeaten)
    h.longestWinless = Math.max(h.longestWinless, winless)
    if (m.goalsAgainst === 0) h.cleanSheets++
    if (m.goalsFor === 0) h.failedToScore++

    // Largest margin; ties go to the higher score (the earlier match stays on a full tie).
    const w = h.biggestWin
    if (margin(m) > 0 && (!w || margin(m) > margin(w) || (margin(m) === margin(w) && m.goalsFor > w.goalsFor!)))
      h.biggestWin = m
    const l = h.biggestLoss
    if (margin(m) < 0 && (!l || margin(m) < margin(l) || (margin(m) === margin(l) && m.goalsAgainst > l.goalsAgainst!)))
      h.biggestLoss = m
    if (m.viewers && (!h.mostViewers || m.viewers > h.mostViewers.viewers!)) h.mostViewers = m
  }
  const home = played.filter((m) => m.home && m.viewers)
  if (home.length > 0) h.homeViewersAvg = Math.round(home.reduce((s, m) => s + m.viewers!, 0) / home.length)
  return h
}

export const MINUTE_BUCKETS = ['1–15', '16–30', '31–45', '46–60', '61–75', '76–90'] as const

export interface MinuteStats {
  scored: number[]
  conceded: number[]
  /** Goals with a recorded minute. */
  total: number
}

/** Goals per 15-minute window. Stoppage time counts to the window it
 *  belongs to (45+ to 31–45, 90+ to 76–90). */
export function goalsByMinute(matches: TeamMatch[]): MinuteStats {
  const scored = MINUTE_BUCKETS.map(() => 0)
  const conceded = MINUTE_BUCKETS.map(() => 0)
  let total = 0
  for (const m of matches) {
    for (const g of m.goals) {
      if (g.minute === null || g.minute < 0) continue
      const i = Math.min(Math.max(Math.ceil(g.minute / 15) - 1, 0), MINUTE_BUCKETS.length - 1)
      ;(g.scored ? scored : conceded)[i]++
      total++
    }
  }
  return { scored, conceded, total }
}

export interface OpponentRecord extends TeamRecord {
  opponentId: number
  name: string
  iconUrl: string | null
}

/** Head-to-head record against every opponent (league matches with a
 *  result), most played first. Name and logo from the latest meeting. */
export function opponentRecords(matches: TeamMatch[]): OpponentRecord[] {
  const byId = new Map<number, TeamMatch[]>()
  for (const m of matches) {
    if (!hasResult(m) || !isLeagueMatch(m)) continue
    const list = byId.get(m.opponentId) ?? []
    list.push(m)
    byId.set(m.opponentId, list)
  }
  return [...byId.entries()]
    .map(([opponentId, list]) => {
      const latest = list.at(-1)!
      return { opponentId, name: latest.opponentName, iconUrl: latest.opponentIconUrl, ...recordOf(list) }
    })
    .sort((a, b) => b.played - a.played || b.points / b.played - a.points / a.played || a.name.localeCompare(b.name))
}

export function formatDifference(diff: number): string {
  return diff > 0 ? `+${diff}` : String(diff)
}

export function formatScore(m: TeamMatch): string {
  return hasResult(m) ? `${m.goalsFor}:${m.goalsAgainst}` : '–:–'
}

const NUMBER = new Intl.NumberFormat('de-DE')
export function formatNumber(n: number): string {
  return NUMBER.format(n)
}

const DATE = new Intl.DateTimeFormat('de-DE', { weekday: 'short', day: '2-digit', month: '2-digit', year: '2-digit' })
export function formatDate(iso: string | null): string {
  if (!iso) return '–'
  const d = new Date(iso)
  return Number.isNaN(d.getTime()) ? '–' : DATE.format(d)
}
