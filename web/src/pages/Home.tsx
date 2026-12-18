import { Link } from 'react-router'
import useSWR from 'swr'

import type { Country, League } from '../api.ts'
import { ErrorNotice, Loading } from '../components/ErrorNotice.tsx'
import { TeamSearch } from '../components/TeamSearch.tsx'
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

function Leagues() {
  const { data, error } = useSWR<Country[]>('/api/countries')
  return (
    <>
      {error && <ErrorNotice error={error} />}
      {!data && !error && <Loading />}
      {data?.map((c) => (
        <section key={c.code} className={styles.country}>
          <h3 className={styles.countryName}>{c.name}</h3>
          <CountryLeagues country={c} />
        </section>
      ))}
    </>
  )
}

export function Home() {
  return (
    <>
      <h1 className={styles.srOnly}>Fußball-Ligen</h1>
      <section className={styles.category} aria-labelledby="home-leagues">
        <h2 id="home-leagues" className={styles.title}>
          Ligen
        </h2>
        <Leagues />
      </section>
      <section className={styles.category} aria-labelledby="home-teams">
        <h2 id="home-teams" className={styles.title}>
          Teams
        </h2>
        <TeamSearch />
      </section>
    </>
  )
}
