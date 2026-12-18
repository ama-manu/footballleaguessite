import { fetcher } from './api.ts'
import type { Country, League, TeamSummary } from './api.ts'
import { teamPath } from './teams.ts'

// Team search on the home page: all teams of all countries are loaded once
// (/api/teams/{country}, a few KB) and filtered in the browser.

export interface SearchableTeam extends TeamSummary {
  country: Country
  href: string
  /** False if the team does not play in the league's newest season. */
  isCurrent: boolean
  /** Index of its league in the country's league list (top league = 0). */
  leagueRank: number
  /** Folded words of name, short name and aliases. */
  words: string[]
}

// Common nicknames / abbreviations that appear in neither name nor short name.
const ALIASES: Record<string, string[]> = {
  'Borussia Dortmund': ['BVB'],
  'FC Bayern München': ['FCB'],
  'Borussia Mönchengladbach': ['BMG', 'Fohlen'],
  'Bayer 04 Leverkusen': ['B04', 'Werkself'],
  'Eintracht Frankfurt': ['SGE'],
  'SV Werder Bremen': ['SVW'],
  'Karlsruher SC': ['KSC'],
  'RB Leipzig': ['RBL'],
  '1. FC Union Berlin': ['FCU'],
  '1. FC Nürnberg': ['FCN', 'Club'],
  'FC Augsburg': ['FCA'],
  'SC Freiburg': ['SCF'],
  'Fortuna Düsseldorf': ['F95'],
  'Hannover 96': ['H96'],
  'VfL Wolfsburg': ['Wölfe'],
  'FC St. Pauli': ['Kiezkicker'],
}

const UMLAUTS: Record<string, string> = { ä: 'ae', ö: 'oe', ü: 'ue', ß: 'ss' }

const stripDiacritics = (s: string) =>
  s
    .normalize('NFKD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/ß/g, 'ss')

/** Lower-case words; umlauts expanded ("muenchen"). */
function foldWords(s: string): string[] {
  return stripDiacritics(s.toLowerCase().replace(/[äöüß]/g, (c) => UMLAUTS[c]))
    .split(/[^a-z0-9]+/)
    .filter(Boolean)
}

/** Searchable words of a text: both "muenchen" and "munchen" spellings. */
function searchWords(s: string): string[] {
  return [...foldWords(s), ...stripDiacritics(s.toLowerCase()).split(/[^a-z0-9]+/).filter(Boolean)]
}

export async function loadTeams(): Promise<SearchableTeam[]> {
  const countries = await fetcher<Country[]>('/api/countries')
  const perCountry = await Promise.all(
    countries.map(async (country) => {
      const [leagues, teams] = await Promise.all([
        fetcher<League[]>(`/api/leagues/${country.code}`),
        fetcher<TeamSummary[]>(`/api/teams/${country.code}`),
      ])
      const newestSeason = new Map<string, number>()
      for (const t of teams) newestSeason.set(t.league, Math.max(newestSeason.get(t.league) ?? 0, t.season))
      return teams.map((t) => ({
        ...t,
        country,
        href: teamPath(country.code, t.name),
        isCurrent: t.season === newestSeason.get(t.league),
        leagueRank: leagues.findIndex((l) => l.shortcut === t.league),
        words: [...new Set([t.name, t.shortName ?? '', ...(ALIASES[t.name] ?? [])].flatMap(searchWords))],
      }))
    }),
  )
  return perCountry.flat()
}

/** Match quality of one query token against a team: 0 = a word starts with
 *  it, 1 = substring of a word (tokens of 3+ characters only), null = none. */
function tokenScore(token: string, words: string[]): number | null {
  if (words.some((w) => w.startsWith(token))) return 0
  if (token.length >= 3 && words.some((w) => w.includes(token))) return 1
  return null
}

/** Teams matching every word of the query, best matches first; among equal
 *  matches, teams currently playing come first, higher leagues first. */
export function searchTeams(teams: SearchableTeam[], query: string): SearchableTeam[] {
  const tokens = foldWords(query)
  if (tokens.length === 0) return []
  const hits: { team: SearchableTeam; score: number }[] = []
  for (const team of teams) {
    let score = 0
    for (const token of tokens) {
      const s = tokenScore(token, team.words)
      if (s === null) {
        score = -1
        break
      }
      score += s
    }
    if (score >= 0) hits.push({ team, score })
  }
  return hits
    .sort(
      (a, b) =>
        a.score - b.score ||
        Number(b.team.isCurrent) - Number(a.team.isCurrent) ||
        a.team.leagueRank - b.team.leagueRank ||
        a.team.name.localeCompare(b.team.name, 'de'),
    )
    .map((h) => h.team)
}
