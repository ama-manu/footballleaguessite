import { Link } from 'react-router'
import useSWR from 'swr'

import type { Country, League } from '../api.ts'
import { ErrorNotice } from '../components/ErrorNotice.tsx'

function CountryLeagues({ country }: { country: Country }) {
  const { data, error } = useSWR<League[]>(`/api/leagues/${country.code}`)
  if (error) return <ErrorNotice error={error} />
  if (!data) return <p>Loading…</p>
  return (
    <ul>
      {data.map((l) => (
        <li key={l.shortcut}>
          <Link to={`/${country.code}/${l.shortcut}`}>{l.name}</Link>
        </li>
      ))}
    </ul>
  )
}

export function Home() {
  const { data, error } = useSWR<Country[]>('/api/countries')
  return (
    <main>
      <h1>Football Leagues</h1>
      {error && <ErrorNotice error={error} />}
      {!data && !error && <p>Loading…</p>}
      {data?.map((c) => (
        <section key={c.code}>
          <h2>{c.name}</h2>
          <CountryLeagues country={c} />
        </section>
      ))}
    </main>
  )
}
