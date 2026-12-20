import type { TeamSummary } from './api.ts'

// Team pages are addressed by a slug of the team name, e.g. "/de/1-fc-koeln".
// The slug is resolved to a team id via the country's team list
// (/api/teams/{country}), then the detail is loaded by id.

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

export function findTeamBySlug(teams: TeamSummary[], slug: string): TeamSummary | undefined {
  return teams.find((t) => teamSlug(t.name) === slug)
}
