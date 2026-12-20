import { useId, useState } from 'react'
import type { ReactNode } from 'react'
import { Link, useSearchParams } from 'react-router'
import useSWR from 'swr'

import type { League, TeamDetail, TeamMatch, TeamSeason, TeamSummary } from '../api.ts'
import { Dropdown } from '../components/Dropdown.tsx'
import { ErrorNotice, Loading } from '../components/ErrorNotice.tsx'
import notice from '../components/Notice.module.scss'
import { PositionChart } from '../components/PositionChart.tsx'
import { TeamLogo } from '../components/TeamLogo.tsx'
import { seasonLabel } from '../selection.ts'
import {
  formatDate,
  formatDifference,
  formatNumber,
  formatScore,
  goalsByMinute,
  highlights,
  isLeagueMatch,
  MINUTE_BUCKETS,
  opponentRecords,
  outcome,
  positionTrack,
  recordOf,
  sumSeasons,
} from '../teamStats.ts'
import type { Outcome, TeamRecord } from '../teamStats.ts'
import { findTeamBySlug, teamPath } from '../teams.ts'
import { zoneFor, ZONE_LABELS } from '../zones.ts'
import styles from './LeaguePage.module.scss'
import t from './TeamPage.module.scss'

// "/:country/:team?season=2025" (dispatched by CountryEntry) — :team is the
// slug of the team name (teams.ts), resolved to an id via /api/teams/{country}.
// Shows everything stored about the team: the selected season (table row,
// position history, home/away split, highlights, goal minutes, matches) and
// all seasons (history, all-time record, head-to-head records).

const OUTCOME_LABEL: Record<Outcome, string> = { W: 'S', D: 'U', L: 'N' }
const OUTCOME_TITLE: Record<Outcome, string> = { W: 'Sieg', D: 'Unentschieden', L: 'Niederlage' }

function OutcomeBadge({ o }: { o: Outcome | null }) {
  if (!o) return <span className={`${t.badge} ${t.badgeNone}`}>–</span>
  return (
    <span className={`${t.badge} ${t[`badge${o}`]}`} title={OUTCOME_TITLE[o]}>
      {OUTCOME_LABEL[o]}
    </span>
  )
}

function Tile({ label, value, detail }: { label: string; value: ReactNode; detail?: ReactNode }) {
  return (
    <div className={t.tile}>
      <span className={t.tileLabel}>{label}</span>
      <span className={t.tileValue}>{value}</span>
      {detail && <span className={t.tileDetail}>{detail}</span>}
    </div>
  )
}

function Section({ title, note, children }: { title: string; note?: ReactNode; children: ReactNode }) {
  return (
    <section className={t.section}>
      <h2 className={t.sectionTitle}>{title}</h2>
      {note && <p className={t.sectionNote}>{note}</p>}
      {children}
    </section>
  )
}

function RecordCells({ r }: { r: TeamRecord }) {
  return (
    <>
      <td className={t.num}>{r.played}</td>
      <td className={t.num}>{r.won}</td>
      <td className={t.num}>{r.drawn}</td>
      <td className={t.num}>{r.lost}</td>
      <td className={`${t.num} ${t.hideMobile}`}>
        {r.goalsFor}:{r.goalsAgainst}
      </td>
      <td className={t.num}>{formatDifference(r.goalsFor - r.goalsAgainst)}</td>
      <td className={`${t.num} ${t.strong}`}>{r.points}</td>
    </>
  )
}

function RecordHead({ first }: { first: string }) {
  return (
    <tr>
      <th scope="col" className={t.left}>
        {first}
      </th>
      <th scope="col" className={t.num} title="Spiele">
        Sp
      </th>
      <th scope="col" className={t.num} title="Siege">
        S
      </th>
      <th scope="col" className={t.num} title="Unentschieden">
        U
      </th>
      <th scope="col" className={t.num} title="Niederlagen">
        N
      </th>
      <th scope="col" className={`${t.num} ${t.hideMobile}`} title="Tore">
        Tore
      </th>
      <th scope="col" className={t.num} title="Tordifferenz">
        +/-
      </th>
      <th scope="col" className={t.num} title="Punkte">
        Pkt
      </th>
    </tr>
  )
}

function matchSummary(m: TeamMatch | undefined): ReactNode {
  if (!m) return undefined
  return `${formatScore(m)} ${m.home ? 'gegen' : 'in'} ${m.opponentShortName ?? m.opponentName}, ${m.matchday}. Sp.`
}

export function TeamPage({ country, team }: { country: string; team: string }) {
  const [params, setParams] = useSearchParams()
  const seasonLabelId = useId()
  const [allOpponents, setAllOpponents] = useState(false)

  const list = useSWR<TeamSummary[]>(`/api/teams/${country}`)
  const summary = list.data ? findTeamBySlug(list.data, team) : undefined
  const detail = useSWR<TeamDetail>(summary ? `/api/teams/${country}/${summary.teamId}` : null)
  const leagues = useSWR<League[]>(`/api/leagues/${country}`)

  const data = detail.data
  // One entry per season year (the higher league if there were two).
  const seasons: TeamSeason[] = (data?.seasons ?? []).filter(
    (s, i, all) => all.findIndex((o) => o.season === s.season) === i,
  )
  const requested = Number(params.get('season'))
  const season = seasons.find((s) => s.season === requested) ?? seasons[0]
  const league = leagues.data?.find((l) => l.shortcut === season?.league)

  const name = data?.team.name ?? summary?.name ?? team
  const error = list.error ?? detail.error
  const loading = (!list.data && !list.error) || (summary && !data && !detail.error)

  return (
    <>
      <nav className={styles.breadcrumb}>
        {season && (
          <>
            <Link to={`/${country}/${season.league}?season=${season.season}`}>{season.leagueName}</Link>{' '}
            <span aria-hidden="true">/</span>{' '}
          </>
        )}
        {name}
      </nav>

      {error && <ErrorNotice error={error} />}
      {loading && <Loading />}
      {list.data && !summary && <p className={notice.notice}>Verein nicht gefunden.</p>}

      {data && season && (
        <>
          <div className={styles.hero}>
            <span className={styles.logoTile}>
              <TeamLogo key={data.team.iconUrl} url={data.team.iconUrl} className={styles.logo} />
            </span>
            <div>
              <h1 className={styles.title}>{data.team.name}</h1>
              <p className={styles.subtitle}>
                {season.leagueName} · Saison {seasonLabel(season.season)}
              </p>
            </div>
          </div>

          <form className={styles.controls} onSubmit={(e) => e.preventDefault()}>
            <div className={`${styles.field} ${styles.dropdownField}`}>
              <span className={styles.fieldLabel} id={seasonLabelId}>
                Saison
              </span>
              <Dropdown
                className={styles.select}
                labelId={seasonLabelId}
                items={seasons.map((s) => ({
                  value: s.season,
                  content: (
                    <span>
                      {seasonLabel(s.season)} <span className={t.muted}>· {s.leagueName}</span>
                    </span>
                  ),
                }))}
                value={season.season}
                onChange={(s) => setParams(new URLSearchParams({ season: String(s) }))}
              />
            </div>
            {season.dataIncomplete && (
              <p
                role="note"
                className={styles.warning}
                title="Der Datenquelle fehlen Ergebnisse dieser Saison, die Werte können daher ungenau sein."
              >
                <strong>Unvollständige Daten</strong> – Werte evtl. ungenau
              </p>
            )}
          </form>

          <SeasonView
            key={`${season.league}-${season.season}`}
            country={country}
            data={data}
            season={season}
            league={league}
          />

          <HistoryView
            data={data}
            seasons={data.seasons}
            leagues={leagues.data ?? []}
            selected={season}
            onSelect={(s) => setParams(new URLSearchParams({ season: String(s) }))}
          />

          <Section
            title="Bilanz gegen Gegner"
            note="Ligaspiele aller Saisons, sortiert nach Anzahl der Begegnungen."
          >
            <OpponentTable
              country={country}
              matches={data.matches}
              all={allOpponents}
              onShowAll={() => setAllOpponents(true)}
            />
          </Section>
        </>
      )}
    </>
  )
}

// ---------------------------------------------------------------------------
// Selected season
// ---------------------------------------------------------------------------

function SeasonView({
  country,
  data,
  season,
  league,
}: {
  country: string
  data: TeamDetail
  season: TeamSeason
  league?: League
}) {
  // Relegation playoffs of that season are listed too (stored under either league).
  const matches = data.matches.filter(
    (m) => m.season === season.season && (m.league === season.league || !isLeagueMatch(m)),
  )
  const leagueMatches = matches.filter((m) => m.league === season.league && isLeagueMatch(m))
  const zone = league ? zoneFor(season.position, season.teamCount, league) : undefined
  const track = positionTrack(data.matchdays, season.league, season.season)
  const h = highlights(leagueMatches)
  const minutes = goalsByMinute(leagueMatches)
  const maxBucket = Math.max(1, ...minutes.scored, ...minutes.conceded)
  const finished = leagueMatches.filter((m) => outcome(m) !== null)
  // Older seasons often lack attendance / venue: drop the column then.
  const hasViewers = matches.some((m) => m.viewers)
  const hasLocation = matches.some((m) => m.location)
  const goalsWithoutMinute = recordOf(finished).goalsFor + recordOf(finished).goalsAgainst - minutes.total

  return (
    <>
      <Section title="Saisonbilanz">
        <div className={t.tiles}>
          <Tile
            label="Platz"
            value={
              <>
                {season.position}
                <span className={t.tileUnit}> / {season.teamCount}</span>
              </>
            }
            detail={
              zone ? (
                <span className={t.zone}>
                  <span className={`${t.swatch} ${t[`zone-${zone}`]}`} aria-hidden="true" />
                  {ZONE_LABELS[zone]}
                </span>
              ) : undefined
            }
          />
          <Tile
            label="Punkte"
            value={season.points}
            detail={season.played > 0 ? `${(season.points / season.played).toFixed(2).replace('.', ',')} pro Spiel` : undefined}
          />
          <Tile label="Spiele" value={season.played} detail={`von ${season.matchdayCount}`} />
          <Tile label="Siege / Unent. / Niederl." value={`${season.won} / ${season.drawn} / ${season.lost}`} />
          <Tile
            label="Tore"
            value={`${season.goalsFor}:${season.goalsAgainst}`}
            detail={`Differenz ${formatDifference(season.goalDifference)}`}
          />
          <Tile
            label="Form"
            value={
              <span className={t.form}>
                {[...season.form].map((c, i) => (
                  <OutcomeBadge key={i} o={c as Outcome} />
                ))}
              </span>
            }
            detail="letzte 5, älteste zuerst"
          />
        </div>
      </Section>

      {track.length > 1 && (
        <Section title="Platzierungsverlauf">
          <div>
            <PositionChart track={track} teamCount={season.teamCount} matchdayCount={season.matchdayCount} />
          </div>
        </Section>
      )}

      <Section title="Heim / Auswärts">
        <div className={t.tableWrap}>
          <table className={t.table}>
            <thead>
              <RecordHead first="" />
            </thead>
            <tbody>
              <tr>
                <th scope="row" className={t.left}>
                  Gesamt
                </th>
                <RecordCells r={recordOf(leagueMatches)} />
              </tr>
              <tr>
                <th scope="row" className={t.left}>
                  Heim
                </th>
                <RecordCells r={recordOf(leagueMatches.filter((m) => m.home))} />
              </tr>
              <tr>
                <th scope="row" className={t.left}>
                  Auswärts
                </th>
                <RecordCells r={recordOf(leagueMatches.filter((m) => !m.home))} />
              </tr>
            </tbody>
          </table>
        </div>
      </Section>

      {finished.length > 0 && (
        <Section title="Saison-Highlights">
          <div className={t.tiles}>
            <Tile label="Höchster Sieg" value={h.biggestWin ? formatScore(h.biggestWin) : '–'} detail={matchSummary(h.biggestWin)} />
            <Tile
              label="Höchste Niederlage"
              value={h.biggestLoss ? formatScore(h.biggestLoss) : '–'}
              detail={matchSummary(h.biggestLoss)}
            />
            <Tile label="Längste Siegesserie" value={h.longestWinStreak} detail="Spiele in Folge" />
            <Tile label="Längste Serie ohne Niederlage" value={h.longestUnbeaten} detail="Spiele in Folge" />
            <Tile label="Längste Serie ohne Sieg" value={h.longestWinless} detail="Spiele in Folge" />
            <Tile label="Zu null gespielt" value={h.cleanSheets} detail="Spiele ohne Gegentor" />
            <Tile label="Ohne eigenes Tor" value={h.failedToScore} detail="Spiele" />
            {h.homeViewersAvg !== undefined && (
              <Tile label="Zuschauerschnitt (Heim)" value={formatNumber(h.homeViewersAvg)} />
            )}
            {h.mostViewers && (
              <Tile
                label="Meiste Zuschauer"
                value={formatNumber(h.mostViewers.viewers!)}
                detail={`${h.mostViewers.home ? 'gegen' : 'in'} ${h.mostViewers.opponentShortName ?? h.mostViewers.opponentName}`}
              />
            )}
          </div>
        </Section>
      )}

      {minutes.total > 0 && (
        <Section
          title="Tore nach Spielminute"
          note={
            goalsWithoutMinute > 0
              ? `${goalsWithoutMinute} Tor(e) ohne Spielminute in den Daten sind nicht enthalten.`
              : undefined
          }
        >
          <div>
            <ul className={t.legend}>
              <li>
                <span className={`${t.swatch} ${t.scored}`} aria-hidden="true" />
                Erzielt
              </li>
              <li>
                <span className={`${t.swatch} ${t.conceded}`} aria-hidden="true" />
                Kassiert
              </li>
            </ul>
            <table className={t.minutes}>
              <thead className={t.srOnly}>
                <tr>
                  <th scope="col">Minute</th>
                  <th scope="col">Erzielt</th>
                  <th scope="col">Kassiert</th>
                </tr>
              </thead>
              <tbody>
                {MINUTE_BUCKETS.map((b, i) => (
                  <tr key={b}>
                    <th scope="row" className={t.minuteLabel}>
                      {b}.
                    </th>
                    {(['scored', 'conceded'] as const).map((k) => (
                      <td key={k} className={t.barCell}>
                        <span className={t.barTrack}>
                          <span
                            className={`${t.bar} ${t[k]}`}
                            // leave room for the value label at the bar end
                            style={{ width: `calc((100% - 2.5rem) * ${minutes[k][i] / maxBucket})` }}
                          />
                          <span className={t.barValue}>{minutes[k][i]}</span>
                        </span>
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </Section>
      )}

      <Section title="Spiele">
        <div className={t.tableWrap}>
          <table className={t.table}>
            <thead>
              <tr>
                <th scope="col" className={t.num} title="Spieltag">
                  Sp.
                </th>
                <th scope="col" className={`${t.left} ${t.hideMobile}`}>
                  Datum
                </th>
                <th scope="col" className={t.num} title="Heim / Auswärts">
                  H/A
                </th>
                <th scope="col" className={t.left}>
                  Gegner
                </th>
                <th scope="col" className={t.num}>
                  Ergebnis
                </th>
                {hasViewers && (
                  <th scope="col" className={`${t.num} ${t.hideMobile}`}>
                    Zuschauer
                  </th>
                )}
                {hasLocation && (
                  <th scope="col" className={`${t.left} ${t.hideMobile}`}>
                    Ort
                  </th>
                )}
              </tr>
            </thead>
            <tbody>
              {matches.map((m) => (
                <tr key={m.matchId}>
                  <td className={t.num}>{isLeagueMatch(m) ? m.matchday : <span title={m.groupName}>Rel.</span>}</td>
                  <td className={`${t.left} ${t.hideMobile} ${t.nowrap}`}>{formatDate(m.dateUtc)}</td>
                  <td className={t.num} title={m.home ? 'Heimspiel' : 'Auswärtsspiel'}>
                    {m.home ? 'H' : 'A'}
                  </td>
                  <td className={t.left}>
                    <Link to={teamPath(country, m.opponentName)} className={t.teamLink}>
                      <TeamLogo key={m.opponentIconUrl} url={m.opponentIconUrl} className={t.teamLogo} />
                      <span className={t.nameLong}>{m.opponentName}</span>
                      <span className={t.nameShort}>{m.opponentShortName ?? m.opponentName}</span>
                    </Link>
                  </td>
                  <td className={`${t.num} ${t.nowrap}`}>
                    <span className={t.result}>
                      <span className={t.strong}>{formatScore(m)}</span>
                      <OutcomeBadge o={outcome(m)} />
                    </span>
                  </td>
                  {hasViewers && (
                    <td className={`${t.num} ${t.hideMobile}`}>{m.viewers ? formatNumber(m.viewers) : '–'}</td>
                  )}
                  {hasLocation && <td className={`${t.left} ${t.hideMobile} ${t.muted}`}>{m.location ?? '–'}</td>}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </Section>
    </>
  )
}

// ---------------------------------------------------------------------------
// All seasons
// ---------------------------------------------------------------------------

function HistoryView({
  data,
  seasons,
  leagues,
  selected,
  onSelect,
}: {
  data: TeamDetail
  seasons: TeamSeason[]
  leagues: League[]
  selected: TeamSeason
  onSelect: (season: number) => void
}) {
  const total = sumSeasons(seasons)
  const perLeague = leagues
    .map((l) => ({ league: l, seasons: seasons.filter((s) => s.league === l.shortcut) }))
    .filter((x) => x.seasons.length > 0)
  const allLeagueMatches = data.matches.filter(isLeagueMatch)
  const all = highlights(allLeagueMatches)

  return (
    <>
      <Section title="Gesamtbilanz" note="Alle gespeicherten Saisons und Ligen.">
        <div className={t.tiles}>
          <Tile label="Saisons" value={seasons.length} detail={`seit ${seasonLabel(seasons.at(-1)!.season)}`} />
          {perLeague.map(({ league, seasons: ls }) => {
            const best = Math.min(...ls.map((s) => s.position))
            const titles = ls.filter((s) => s.position === 1 && s.isComplete).length
            return (
              <Tile
                key={league.shortcut}
                label={league.name}
                value={
                  <>
                    {ls.length}
                    <span className={t.tileUnit}> Saison{ls.length === 1 ? '' : 's'}</span>
                  </>
                }
                detail={`bester Platz ${best}${titles > 0 ? ` · ${titles}× Erster` : ''}`}
              />
            )
          })}
          <Tile label="Spiele" value={formatNumber(total.played)} detail={`${total.won} S · ${total.drawn} U · ${total.lost} N`} />
          <Tile
            label="Tore"
            value={`${formatNumber(total.goalsFor)}:${formatNumber(total.goalsAgainst)}`}
            detail={`Differenz ${formatDifference(total.goalsFor - total.goalsAgainst)}`}
          />
          <Tile label="Punkte" value={formatNumber(total.points)} />
          <Tile label="Höchster Sieg" value={all.biggestWin ? formatScore(all.biggestWin) : '–'} detail={historicMatch(all.biggestWin)} />
          <Tile
            label="Höchste Niederlage"
            value={all.biggestLoss ? formatScore(all.biggestLoss) : '–'}
            detail={historicMatch(all.biggestLoss)}
          />
          {all.mostViewers && (
            <Tile label="Zuschauerrekord" value={formatNumber(all.mostViewers.viewers!)} detail={historicMatch(all.mostViewers)} />
          )}
        </div>
      </Section>

      <Section title="Alle Saisons">
        <div className={t.tableWrap}>
          <table className={t.table}>
            <thead>
              <tr>
                <th scope="col" className={t.left}>
                  Saison
                </th>
                <th scope="col" className={t.left}>
                  Liga
                </th>
                <th scope="col" className={t.num} title="Platz">
                  Pl.
                </th>
                <th scope="col" className={t.num} title="Spiele">
                  Sp
                </th>
                <th scope="col" className={`${t.num} ${t.hideMobile}`} title="Siege">
                  S
                </th>
                <th scope="col" className={`${t.num} ${t.hideMobile}`} title="Unentschieden">
                  U
                </th>
                <th scope="col" className={`${t.num} ${t.hideMobile}`} title="Niederlagen">
                  N
                </th>
                <th scope="col" className={`${t.num} ${t.hideMobile}`} title="Tore">
                  Tore
                </th>
                <th scope="col" className={t.num} title="Tordifferenz">
                  +/-
                </th>
                <th scope="col" className={t.num} title="Punkte">
                  Pkt
                </th>
              </tr>
            </thead>
            <tbody>
              {seasons.map((s) => {
                const league = leagues.find((l) => l.shortcut === s.league)
                const zone = league ? zoneFor(s.position, s.teamCount, league) : undefined
                const isSelected = s.season === selected.season && s.league === selected.league
                return (
                  <tr key={`${s.league}-${s.season}`} className={isSelected ? t.selected : undefined}>
                    <th scope="row" className={t.left}>
                      <button type="button" className={t.linkButton} onClick={() => onSelect(s.season)}>
                        {seasonLabel(s.season)}
                      </button>
                      {s.dataIncomplete && (
                        <span className={t.incomplete} title="unvollständige Daten">
                          *
                        </span>
                      )}
                    </th>
                    <td className={`${t.left} ${t.nowrap}`}>{s.leagueName}</td>
                    <td className={t.num}>
                      <span className={t.zone} title={zone ? ZONE_LABELS[zone] : undefined}>
                        <span className={`${t.swatch} ${zone ? t[`zone-${zone}`] : ''}`} aria-hidden="true" />
                        {s.position}
                      </span>
                    </td>
                    <td className={t.num}>{s.played}</td>
                    <td className={`${t.num} ${t.hideMobile}`}>{s.won}</td>
                    <td className={`${t.num} ${t.hideMobile}`}>{s.drawn}</td>
                    <td className={`${t.num} ${t.hideMobile}`}>{s.lost}</td>
                    <td className={`${t.num} ${t.hideMobile}`}>
                      {s.goalsFor}:{s.goalsAgainst}
                    </td>
                    <td className={t.num}>{formatDifference(s.goalDifference)}</td>
                    <td className={`${t.num} ${t.strong}`}>{s.points}</td>
                  </tr>
                )
              })}
            </tbody>
          </table>
        </div>
        {seasons.some((s) => s.dataIncomplete) && (
          <p className={t.sectionNote}>* unvollständige Daten, Werte evtl. ungenau</p>
        )}
      </Section>
    </>
  )
}

function historicMatch(m: TeamMatch | undefined): string | undefined {
  if (!m) return undefined
  return `${m.home ? 'gegen' : 'in'} ${m.opponentShortName ?? m.opponentName}, ${seasonLabel(m.season)}`
}

function OpponentTable({
  country,
  matches,
  all,
  onShowAll,
}: {
  country: string
  matches: TeamMatch[]
  all: boolean
  onShowAll: () => void
}) {
  const records = opponentRecords(matches)
  const shown = all ? records : records.slice(0, 10)
  return (
    <>
      <div className={t.tableWrap}>
        <table className={t.table}>
          <thead>
            <RecordHead first="Gegner" />
          </thead>
          <tbody>
            {shown.map((r) => (
              <tr key={r.opponentId}>
                <th scope="row" className={t.left}>
                  <Link to={teamPath(country, r.name)} className={t.teamLink}>
                    <TeamLogo key={r.iconUrl} url={r.iconUrl} className={t.teamLogo} />
                    <span>{r.name}</span>
                  </Link>
                </th>
                <RecordCells r={r} />
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {!all && records.length > shown.length && (
        <button type="button" className={t.showAll} onClick={onShowAll}>
          Alle {records.length} Gegner anzeigen
        </button>
      )}
    </>
  )
}
