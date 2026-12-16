# processData.tsx — Data Calculation Logic

Source: `src/lib/processData.tsx` (exported entry point: `processData`)
Input: raw OpenLigaDB match data (`https://api.openligadb.de/`) plus a `LeagueConfig` and a `seasonStartYear`.
Output: `SeasonData` — per-matchday league tables with positions, position changes, form, and a season-completion flag.

## Data flow

    raw API JSON (any[])
        |
        v
    excludeRelegationMatches()   -- keep only groups whose name contains "Spieltag"
        |
        v
    transformMatches()           -- rename/normalize fields into typed Match[]
        |
        v
    groupMatchesByMatchday()     -- for matchday 1..N:
        |                            calculateTable(matchday matches, previous table)
        |                            -> chained: each matchday's table is built
        |                               incrementally from the previous matchday's
        v
    SeasonData { config, season, matchdays[], isComplete }

`isComplete` is computed by `checkAllPlayed()` over ALL matches of the season.

## Functions

### checkAllPlayed(matches, seasonStartYear): boolean

Determines whether a season is complete.

1. If `seasonStartYear < current year` (i.e. the season is in the past), return `true` unconditionally — past seasons are assumed fully played.
2. Otherwise return `true` only if `match.matchIsFinished` is truthy for every match (`matches.every(...)`).

### transformMatches(matches: any[]): Match[]

Maps the raw OpenLigaDB API objects into the internal `Match` type. Pure field renaming/nesting — no statistics computed here except `winner`.

Field mapping:

| API field                | Internal field                                        |
|--------------------------|--------------------------------------------------------|
| `matchID`                | `matchId`                                              |
| `matchDateTime`          | `matchDateTime`                                        |
| `timeZoneID`             | `timeZoneId`                                           |
| `group.groupOrderID`     | `matchday.number`                                      |
| `group.groupID`          | `matchday.matchdayId`                                  |
| `team1` / `team2`        | nested `{ teamId, teamName, shortName, teamIconUrl }`  |
| `lastUpdateDateTime`     | `lastUpdateDateTime`                                   |
| `matchIsFinished`        | `matchIsFinished`                                      |
| `matchResults[]`         | `matchResults[]` (renamed ids: `resultID`->`resultId`, `resultOrderID`->`resultOrderId`, `resultTypeID`->`resultTypeId`); defaults to `[]` via `?? []` |
| —                        | `winner` = `calculateResult(match.matchResults)`       |
| `goals[]`                | `goals[]` (renamed ids: `goalID`->`goalId`, `goalGetterID`->`goalGetterId`); defaults to `[]` via `?? []` |
| `location`               | `location`                                             |
| `numberOfViewers`        | `numberOfViewers`                                      |

### excludeRelegationMatches(matches: any[], config: LeagueConfig): any[]

Filters out groups that do not belong to the league rounds:

- Keep a match only if `match.group.groupName` includes the string `"Spieltag"` (German for "matchday"/"round").
- Groups like promotion/relegation playoffs ("Auf- und Abstiegsspiele") and other non-round groups are dropped.
- Note: the `config` parameter is unused in the active implementation; an older commented-out variant used `config.size` to exclude the first `(config.size - 1) * 2` matchdays.

### calculateResult(matchResults): "team1" | "team2" | "draw" | null

Derives the match winner from the final-score result:

1. Empty `matchResults` -> `null`.
2. Find the result whose `resultName === "Endergebnis"` (German: "final result"). If absent -> `null`.
3. Compare `pointsTeam1` vs `pointsTeam2` of that result:
   - `pointsTeam1 > pointsTeam2` -> `"team1"`
   - `pointsTeam1 < pointsTeam2` -> `"team2"`
   - equal -> `"draw"`

### groupMatchesByMatchday(matches: Match[], seasonStartYear: number): Matchday[]

Builds the matchday array for the whole season by chaining tables:

1. `maxMatchdayNumber = Math.max(...matches.map(m => m.matchday.number))`.
2. Loop `index` from 1 to `maxMatchdayNumber`:
   - Collect all matches with `matchday.number === index`.
   - Compute `calculateTable(indexMatches, previousTable)`; the result becomes the `previousTable` for the next iteration (cumulative standings).
   - Push `{ matchdayNumber: index, isFinished: checkAllPlayed(indexMatches, seasonStartYear), table }`.
3. `matchday.matches` is deliberately commented out — each Matchday stores only the table snapshot, not the raw matches.

Consequences: tables exist for every matchday number 1..N (even empty matchdays copy the previous table), and every table reflects all matches played up to that matchday.

### calculateTable(matches: Match[], previousTable: LeagueTable | null): LeagueTable

Core standings calculation. Builds the current matchday's table from scratch and then merges it into the previous table.

Step 1 — collect this matchday's deltas (`tempTable`):

- For each match, create two zeroed `TableEntry` objects (one per team, `position: 0`, `positionChange: null`).
- Only if `match.matchIsFinished`:
  - Determine the final result: the entry in `match.matchResults` with the highest `resultOrderId` (`Math.max(...resultOrderIds)`), not necessarily the one named "Endergebnis".
  - `matchesPlayed++` for both teams (done even if no result object was found).
  - If a result exists, add to goals:
    - team1: `goalsFor += pointsTeam1`, `goalsAgainst += pointsTeam2`, `goalDifference += pointsTeam1 - pointsTeam2`
    - team2: mirrored (goals swapped).
    - Note: `goalDifference` is accumulated incrementally and equals `goalsFor - goalsAgainst` only because it is updated in lockstep with both goal columns.
  - Apply outcome from `match.winner` (computed by `calculateResult`, i.e. from the "Endergebnis" result):
    - `"team1"`: team1 wins (+1 W, +3 points, form "W"); team2 loses (+1 L, form "L")
    - `"team2"`: team2 wins (+1 W, +3 points, form "W"); team1 loses (+1 L, form "L")
    - `"draw"`: both +1 draw, +1 point, form "D"
    - `null` (no "Endergebnis"): nothing is added — but `matchesPlayed` was already incremented.
- Both entries are pushed to `tempTable` regardless of finished state (unplayed matches contribute zeroed rows).

Step 2 — merge into the cumulative table (`newTable`):

- If `previousTable !== null` (all matchdays after the first):
  - For each team in `previousTable`, look up its `tempTable` entry by `teamId`:
    - Found: add the previous cumulative values to the current delta values (`matchesPlayed`, `wins`, `draws`, `losses`, `goalsFor`, `goalsAgainst`, `goalDifference`, `points` all summed), concatenate form strings as `[...previousForm, ...currentForm]`, and push the merged entry.
    - Not found (team did not play this matchday): push the previous entry unchanged (stale position, stale form).
- If `previousTable === null` (first matchday): copy `tempTable` entries into `newTable` as-is.
- Fallback (redundant in practice): if `newTable.length < previousTable.length`, re-add any previous-table teams missing from `newTable` — the merge loop above already pushes every previous team, so this branch never triggers with well-formed input.

Step 3 — finish:

- `sortTable(newTable)` — rank and assign positions.
- `calculatePositionChange(newTable, previousTable)` — mark up/down vs. previous matchday.
- Return `newTable`.

### sortTable(table: LeagueTable): LeagueTable

Sorts in place (mutates via `Array.prototype.sort`) and assigns positions:

1. `points` descending (most points first).
2. Tie-break: `goalDifference` descending.
3. Tie-break: `goalsFor` descending.
4. Final tie-break: team name ascending, using `localeCompare`, with a leading number+dot prefix stripped first (`name.replace(/^\d+\.\s*/, "")`, e.g. "1. FC Köln" -> "FC Köln") so numeric prefixes do not skew alphabetical ordering.
5. After sorting, `position` is assigned as `index + 1`.

### calculatePositionChange(table, previousTable: LeagueTable | null): void

Mutates `table` entries in place:

- No previous table -> return immediately (first matchday: no movement).
- For each new-table team, find its previous-table entry by `teamId`:
  - previous position lower number (better) than current -> `positionChange = "up"`
  - previous position higher number (worse) than current -> `positionChange = "down"`
  - equal (or team not found) -> left as `null` (initialized in `calculateTable`).

### processData(data: any[], config: LeagueConfig, seasonStartYear: number): SeasonData

Orchestrator, called per season (e.g. from `/[country]/[league]/page.tsx`):

1. `tempMatches = excludeRelegationMatches(data, config)` — drop non-"Spieltag" groups.
2. `matches = transformMatches(tempMatches)` — normalize to typed `Match[]`.
3. Build and return `SeasonData`:
   - `config` — the league configuration, echoed back.
   - `season` — `seasonStartYear`.
   - `matchdays` — `groupMatchesByMatchday(matches, seasonStartYear)`.
   - `isComplete` — `checkAllPlayed(matches, seasonStartYear)` over the whole season.
   - `allMatches` field is commented out (not returned).

## Constants and conventions

| Item                | Value                                                        |
|---------------------|--------------------------------------------------------------|
| Win                 | 3 points, form "W"                                            |
| Draw                | 1 point, form "D"                                             |
| Loss                | 0 points, form "L"                                            |
| Final-score result  | `resultName === "Endergebnis"` (used for `winner`)           |
| Final result for stats | highest `resultOrderId` in `matchResults`                  |
| Round-group filter  | `groupName` contains `"Spieltag"`                            |
| Team-name cleanup   | strip leading `^\d+\.\s*` before alphabetical tie-break      |
| Form string         | cumulative, oldest result first, unbounded length            |

## Notes and edge cases

- Unfinished matches: entries are still created (zeroed) but no stats are applied; `matchesPlayed` is incremented as soon as the match is flagged finished, even if no result object with a final score exists — and if there is no "Endergebnis" result, `winner` is `null` so no W/D/L/points are recorded for a finished match.
- Winner source vs. goal source mismatch: `winner` comes from the result named "Endergebnis", while goals come from the result with the highest `resultOrderId`. These are normally the same record, but the code does not enforce it.
- Cumulative-by-chaining design: matchday N's table = matchday N-1's table + matchday N deltas, so tables for empty or skipped matchday numbers still exist (copies of the previous table) and every stored table is season-to-date, not matchday-only.
- Teams absent from a matchday keep their old table row (including old position/form) via the merge branch; teams that appear in a matchday but were missing from `previousTable` would be dropped by the merge loop (cannot happen in a full league where every team plays every matchday, but possible with partial data).
- `sortTable` mutates the array passed in; `calculatePositionChange` mutates entries in place.
- The position-change logic never assigns a neutral value beyond the initial `null`; a team that drops and later re-enters keeps whatever state the merge left it with.
- `config.size`, promotion/relegation and European-spot fields from `LeagueConfig` are NOT used in `processData` — they are consumed by the UI/routing layer only.
- **Verified 2026-12-16 against live OpenLigaDB:** the "highest `resultOrderId`" goal source is the HALFTIME result in older seasons (bl1 2008/2012: Endergebnis has orderID 1, Halbzeit orderID 2; bl1 2003 and bl3 2008 use resultTypeID 0 for both). So the legacy goal columns are wrong for those seasons while the winner (by name "Endergebnis") is right. The rebuild uses the name only — see REBUILD-PLAN §5.
- `checkAllPlayed`'s wall-clock rule marks the running season complete from January to July (`seasonStartYear < currentYear`). The rebuild replaces it with a data-based rule — see REBUILD-PLAN §5 fix #5.
