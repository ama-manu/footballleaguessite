import { Link } from 'react-router'
import useSWR from 'swr'

import { ErrorNotice, Loading } from '../components/ErrorNotice.tsx'
import notice from '../components/Notice.module.scss'
import { TeamLogo } from '../components/TeamLogo.tsx'
import { findTeam } from '../teams.ts'
import styles from './LeaguePage.module.scss'

// "/:country/:team" (dispatched by CountryEntry) — :team is the slug of the
// team name (teams.ts). The team is looked up across the country's leagues.

export function TeamPage({ country, team }: { country: string; team: string }) {
  const { data, error, isLoading } = useSWR(['team', country, team], () => findTeam(country, team))

  return (
    <>
      <nav className={styles.breadcrumb}>
        {data && (
          <>
            <Link to={`/${country}/${data.league.shortcut}`}>{data.league.name}</Link>{' '}
            <span aria-hidden="true">/</span>{' '}
          </>
        )}
        {data?.row.teamName ?? team}
      </nav>

      {error && <ErrorNotice error={error} />}
      {isLoading && <Loading />}
      {data === null && <p className={notice.notice}>Verein nicht gefunden.</p>}

      {data && (
        <div className={styles.hero}>
          <span className={styles.logoTile}>
            <TeamLogo key={data.row.iconUrl} url={data.row.iconUrl} className={styles.logo} />
          </span>
          <div>
            <h1 className={styles.title}>{data.row.teamName}</h1>
            <p className={styles.subtitle}>{data.league.name}</p>
          </div>
        </div>
      )}
    </>
  )
}
