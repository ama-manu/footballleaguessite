import { Link } from 'react-router'
import useSWR from 'swr'

import type { Country, League } from '../api.ts'
import { ErrorNotice, Loading } from '../components/ErrorNotice.tsx'
import styles from './Home.module.scss'

function CountryLeagues({ country }: { country: Country }) {
  const { data, error } = useSWR<League[]>(`/api/leagues/${country.code}`)
  if (error) return <ErrorNotice error={error} />
  if (!data) return <Loading />
  return (
    <ul className={styles.grid}>
      {data.map((l) => (
        <li key={l.shortcut}>
          <Link to={`/${country.code}/${l.shortcut}`} className={styles.card}>
            <span className={styles.logoTile}>
              <img src={l.logoUrl} alt="" className={styles.logo} />
            </span>
            <span className={styles.cardName}>{l.name}</span>
            <span className={styles.cardCta}>Zur Tabelle →</span>
          </Link>
        </li>
      ))}
    </ul>
  )
}

export function Home() {
  const { data, error } = useSWR<Country[]>('/api/countries')
  return (
    <>
      <h1 className={styles.title}>Ligen</h1>
      {error && <ErrorNotice error={error} />}
      {!data && !error && <Loading />}
      {data?.map((c) => (
        <section key={c.code} className={styles.country}>
          <h2 className={styles.countryName}>{c.name}</h2>
          <CountryLeagues country={c} />
        </section>
      ))}
    </>
  )
}
