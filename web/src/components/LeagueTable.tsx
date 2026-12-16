import type { TableRow } from '../api.ts'

// League table (REBUILD-PLAN §7): written from scratch, unstyled, same
// columns as the old table.

function formatDifference(diff: number): string {
  return diff > 0 ? `+${diff}` : String(diff)
}

export function LeagueTable({ rows, caption }: { rows: TableRow[]; caption?: string }) {
  return (
    <table>
      {caption && <caption>{caption}</caption>}
      <thead>
        <tr>
          <th scope="col" title="Position">#</th>
          <th scope="col">Team</th>
          <th scope="col" title="Matches played">Pl</th>
          <th scope="col" title="Wins">W</th>
          <th scope="col" title="Draws">D</th>
          <th scope="col" title="Losses">L</th>
          <th scope="col">Goals</th>
          <th scope="col" title="Goal difference">Diff</th>
          <th scope="col" title="Points">Pts</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.teamId}>
            <td>{r.position}</td>
            <th scope="row">{r.teamName}</th>
            <td>{r.played}</td>
            <td>{r.won}</td>
            <td>{r.drawn}</td>
            <td>{r.lost}</td>
            <td>
              {r.goalsFor}:{r.goalsAgainst}
            </td>
            <td>{formatDifference(r.goalDifference)}</td>
            <td>{r.points}</td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}
