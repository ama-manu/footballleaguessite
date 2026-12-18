import { useParams } from 'react-router'
import useSWR from 'swr'

import type { League } from '../api.ts'
import { ErrorNotice, Loading } from '../components/ErrorNotice.tsx'
import { LeaguePage } from './LeaguePage.tsx'
import { TeamPage } from './TeamPage.tsx'

// "/:country/:slug" is either a league ("/de/bl1") or a team
// ("/de/1-fc-koeln"): league shortcuts take precedence, anything else is
// treated as a team slug.

export function CountryEntry() {
  const { country = '', slug = '' } = useParams()
  const { data, error } = useSWR<League[]>(`/api/leagues/${country}`)

  if (error) return <ErrorNotice error={error} />
  if (!data) return <Loading />
  if (data.some((l) => l.shortcut === slug)) return <LeaguePage key={slug} country={country} league={slug} />
  return <TeamPage key={slug} country={country} team={slug} />
}
