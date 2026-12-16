import type { League } from './api.ts'

// Table zones (colour markers + legend). Sizes come from the league config
// (/api/leagues). Top zones are counted down from position 1 in this order,
// bottom zones up from the last position.

export type Zone = 'ucl' | 'uel' | 'uecl' | 'up' | 'relup' | 'reldown' | 'down'

export const ZONE_LABELS: Record<Zone, string> = {
  ucl: 'UEFA Champions League',
  uel: 'UEFA Europa League',
  uecl: 'UEFA Conference League',
  up: 'Aufstieg',
  relup: 'Relegation (Aufstieg)',
  reldown: 'Relegation (Abstieg)',
  down: 'Abstieg',
}

const TOP: Zone[] = ['ucl', 'uel', 'uecl', 'up', 'relup']
const BOTTOM: Zone[] = ['down', 'reldown'] // from the last position upwards

export function zoneFor(position: number, teamCount: number, league: League): Zone | undefined {
  let edge = 0
  for (const z of TOP) {
    edge += league[z]
    if (position <= edge) return z
  }
  let fromBottom = teamCount - position + 1
  for (const z of BOTTOM) {
    if (fromBottom <= league[z]) return z
    fromBottom -= league[z]
  }
  return undefined
}

/** Zones this league actually uses, in table order (for the legend). */
export function activeZones(league: League): Zone[] {
  const order: Zone[] = [...TOP, 'reldown', 'down']
  return order.filter((z) => league[z] > 0)
}
