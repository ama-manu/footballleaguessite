import { Link } from 'react-router'

import type { League, TableRow } from '../api.ts'
import { activeZones, zoneFor, ZONE_LABELS } from '../zones.ts'
import styles from './LeagueTable.module.scss'
import { TeamLogo } from './TeamLogo.tsx'

// League table (REBUILD-PLAN §7): written from scratch. Columns as the old
// table, plus zone markers, team logos and position-change arrows (owner
// decision 2026-12-17). Styling modelled on bundesliga.com's table.

function formatDifference(diff: number): string {
  return diff > 0 ? `+${diff}` : String(diff)
}

function PositionChange({ change }: { change: number | null }) {
  if (change === null) return <span className={styles.change} aria-hidden="true" />
  if (change > 0)
    return (
      <span className={`${styles.change} ${styles.up}`} title={`${change} Platz/Plätze verbessert`}>
        ▲<span className={styles.srOnly}>{change} Plätze verbessert</span>
      </span>
    )
  if (change < 0)
    return (
      <span className={`${styles.change} ${styles.down}`} title={`${-change} Platz/Plätze verschlechtert`}>
        ▼<span className={styles.srOnly}>{-change} Plätze verschlechtert</span>
      </span>
    )
  return (
    <span className={`${styles.change} ${styles.same}`} title="Unverändert">
      ●<span className={styles.srOnly}>unverändert</span>
    </span>
  )
}

function TeamCell({ row }: { row: TableRow }) {
  return (
    <>
      <TeamLogo key={row.iconUrl} url={row.iconUrl} className={styles.logo} />
      <span className={styles.nameLong}>{row.teamName}</span>
      <span className={styles.nameShort} aria-hidden="true">
        {row.shortName ?? row.teamName}
      </span>
    </>
  )
}

export function LeagueTable({
  rows,
  league,
  caption,
  teamHref,
}: {
  rows: TableRow[]
  league?: League
  caption?: string
  /** When given, team names link to this URL (the team page). */
  teamHref?: (row: TableRow) => string
}) {
  const zones = league ? activeZones(league) : []
  return (
    <div className={styles.wrapper}>
      <div className={styles.scroll}>
        <table className={styles.table}>
          {caption && <caption className={styles.caption}>{caption}</caption>}
          <thead>
            <tr>
              <th scope="col" className={styles.pos} title="Platz">
                #
              </th>
              <th scope="col" className={styles.team}>
                Verein
              </th>
              <th scope="col" className={`${styles.num} ${styles.count}`} title="Spiele">
                Sp
              </th>
              <th scope="col" className={`${styles.num} ${styles.count} ${styles.hideMobile}`} title="Siege">
                S
              </th>
              <th scope="col" className={`${styles.num} ${styles.count} ${styles.hideMobile}`} title="Unentschieden">
                U
              </th>
              <th scope="col" className={`${styles.num} ${styles.count} ${styles.hideMobile}`} title="Niederlagen">
                N
              </th>
              <th scope="col" className={`${styles.num} ${styles.goals} ${styles.hideMobile}`} title="Tore">
                Tore
              </th>
              <th scope="col" className={`${styles.num} ${styles.diff}`} title="Tordifferenz">
                +/-
              </th>
              <th scope="col" className={`${styles.num} ${styles.points}`} title="Punkte">
                Pkt
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => {
              const zone = league ? zoneFor(r.position, rows.length, league) : undefined
              return (
                <tr key={r.teamId} className={zone ? styles[`zone-${zone}`] : undefined}>
                  <td className={styles.pos}>
                    <span className={styles.posInner}>
                      <span className={styles.posNumber}>{r.position}</span>
                      <PositionChange change={r.positionChange} />
                    </span>
                  </td>
                  <th scope="row" className={styles.team}>
                    {teamHref ? (
                      <Link to={teamHref(r)} className={`${styles.teamInner} ${styles.teamLink}`}>
                        <TeamCell row={r} />
                      </Link>
                    ) : (
                      <span className={styles.teamInner}>
                        <TeamCell row={r} />
                      </span>
                    )}
                  </th>
                  <td className={`${styles.num} ${styles.count}`}>{r.played}</td>
                  <td className={`${styles.num} ${styles.count} ${styles.hideMobile}`}>{r.won}</td>
                  <td className={`${styles.num} ${styles.count} ${styles.hideMobile}`}>{r.drawn}</td>
                  <td className={`${styles.num} ${styles.count} ${styles.hideMobile}`}>{r.lost}</td>
                  <td className={`${styles.num} ${styles.goals} ${styles.hideMobile}`}>
                    {r.goalsFor}:{r.goalsAgainst}
                  </td>
                  <td className={`${styles.num} ${styles.diff}`}>{formatDifference(r.goalDifference)}</td>
                  <td className={`${styles.num} ${styles.points}`}>{r.points}</td>
                </tr>
              )
            })}
          </tbody>
        </table>
      </div>
      {zones.length > 0 && (
        <ul className={styles.legend}>
          {zones.map((z) => (
            <li key={z} className={styles[`zone-${z}`]}>
              <span className={styles.swatch} aria-hidden="true" />
              {ZONE_LABELS[z]}
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}
