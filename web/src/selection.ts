import type { SeasonMeta } from './api.ts'

// Default selection when opening a league page (REBUILD-PLAN §7).

/** Newest season; if it has not started yet and the previous season is
 *  complete, the previous one instead. `seasons` sorted ascending. */
export function defaultSeason(seasons: SeasonMeta[]): SeasonMeta | undefined {
  const newest = seasons.at(-1)
  const previous = seasons.at(-2)
  if (newest && !newest.isStarted && previous?.isComplete) return previous
  return newest
}

/** Last finished matchday, else 1. */
export function defaultMatchday(season: SeasonMeta): number {
  return season.lastFinishedMatchday ?? 1
}

export function seasonLabel(season: number): string {
  return `${season}/${String((season + 1) % 100).padStart(2, '0')}`
}
