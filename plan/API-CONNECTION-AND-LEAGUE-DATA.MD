# API Connection & League Data

Extracted from `src/lib/leagues.tsx` (exact data) and `src/app/[country]/[league]/page.tsx` (connection logic).
Generated: 2026-12-10

---

## 1. League Data (exact, from `src/lib/leagues.tsx`)

The default export is a `Country[]` array with one country ("Deutschland", `internalURL: 'de'`) containing three leagues.

### Germany — `de`

| Field        | 1. Bundesliga | 2. Bundesliga | 3. Liga |
|--------------|---------------|---------------|---------|
| topLeague    | true          | false         | false   |
| shortcut     | `bl1`         | `bl2`         | `bl3`   |
| dbUrl        | `https://api.openligadb.de/` | `https://api.openligadb.de/` | `https://api.openligadb.de/` |
| logoURL      | `https://www.bundesliga.com/assets/logo/bundesliga_pos.svg` | `https://www.bundesliga.com/assets/logo/2bundesliga_pos.svg` | `https://upload.wikimedia.org/wikipedia/commons/e/ec/3._Liga_Wordmark.svg` |
| wordmarkURL  | `https://upload.wikimedia.org/wikipedia/commons/1/15/Bundesliga_logo.svg` | `https://upload.wikimedia.org/wikipedia/commons/5/58/2._Bundesliga_Wordmark.svg` | `https://upload.wikimedia.org/wikipedia/commons/e/ec/3._Liga_Wordmark.svg` |
| size (teams) | 18            | 18            | 20      |
| ucl (Champions League spots)   | 4 | 0 | 0 |
| uel (Europa League spots)      | 1 | 0 | 0 |
| uecl (Conference League spots) | 1 | 0 | 0 |
| up (direct promotion)          | 0 | 2 | 2 |
| relup (playoff promotion)      | 0 | 1 | 1 |
| reldown (playoff relegation)   | 1 | 1 | 0 |
| down (direct relegation)       | 2 | 2 | 4 |
| startYear    | 2003          | 2006          | 2008    |

### Raw data (verbatim)

```tsx
const countries: Country[] = [
    {
        name: 'Deutschland',
        internalURL: 'de',
        leagues: [
            {
                name: '1. Bundesliga',
                topLeague: true,
                shortcut: 'bl1',
                dbUrl: 'https://api.openligadb.de/',
                logoURL: 'https://www.bundesliga.com/assets/logo/bundesliga_pos.svg',
                wordmarkURL: 'https://upload.wikimedia.org/wikipedia/commons/1/15/Bundesliga_logo.svg',
                size: 18,
                ucl: 4,
                uel: 1,
                uecl: 1,
                up: 0,
                relup: 0,
                reldown: 1,
                down: 2,
                startYear: 2003,
            },
            {
                name: '2. Bundesliga',
                topLeague: false,
                shortcut: 'bl2',
                dbUrl: 'https://api.openligadb.de/',
                logoURL: 'https://www.bundesliga.com/assets/logo/2bundesliga_pos.svg',
                wordmarkURL: 'https://upload.wikimedia.org/wikipedia/commons/5/58/2._Bundesliga_Wordmark.svg',
                size: 18,
                ucl: 0,
                uel: 0,
                uecl: 0,
                up: 2,
                relup: 1,
                reldown: 1,
                down: 2,
                startYear: 2006,
            },
            {
                name: '3. Liga',
                topLeague: false,
                shortcut: 'bl3',
                dbUrl: 'https://api.openligadb.de/',
                logoURL: 'https://upload.wikimedia.org/wikipedia/commons/e/ec/3._Liga_Wordmark.svg',
                wordmarkURL: 'https://upload.wikimedia.org/wikipedia/commons/e/ec/3._Liga_Wordmark.svg',
                size: 20,
                ucl: 0,
                uel: 0,
                uecl: 0,
                up: 2,
                relup: 1,
                reldown: 0,
                down: 4,
                startYear: 2008,
            },
        ],
    },
];
```

Note: the file also contains a large commented-out legacy `leagues` array (old structure with `externalURL` per league, including a commented-out Austria `Österreich` entry). It is not used.

---

## 2. Connection Logic (from `src/app/[country]/[league]/page.tsx`)

### 2.1 Data source

- Provider: **OpenLigaDB** (https://api.openligadb.de/)
- Base URL per league comes from the `dbUrl` field in `leagues.tsx` (all three leagues currently share the same base URL).
- All fetching happens **server-side** in the Next.js page component (routes: `/[country]/[league]`).
- Rendering mode: `export const dynamic = "force-static"` — pages are statically generated at build time.

### 2.2 Endpoints used

| Purpose              | URL pattern                                        | Example                                |
|----------------------|----------------------------------------------------|----------------------------------------|
| Match data (all)     | `{dbUrl}getmatchdata/{shortcut}/{season}`          | `https://api.openligadb.de/getmatchdata/bl1/2024` |
| Current matchday     | `{dbUrl}getcurrentgroup/{shortcut}`                | `https://api.openligadb.de/getcurrentgroup/bl1`   |

`{shortcut}` is the league shortcut from the data table above (`bl1`, `bl2`, `bl3`).
`{season}` is a plain season start year (e.g. `2024` for the 2024/25 season).

### 2.3 Season range rule

```ts
const currentMonth = new Date().getMonth() + 1; // 1-12
const maxYear = currentMonth >= 8 ? currentYear : currentYear - 1;
```

Seasons are included from `league.startYear` up to `maxYear`:
- If the current month is August or later → current year counts as the latest (new) season.
- Otherwise → the previous year is the latest season.
- `generateStaticParams()` uses the same rule to pre-build all `/de/bl1/...`-style routes.

### 2.4 `getLeagueData(params)` — full season data

1. Iterate all countries → find country where `internalURL === params.country`.
2. Iterate leagues → find league where `shortcut === params.league`.
3. Loop `season` from `tempLeague.startYear` to `maxYear`.
4. For each season:
   - `fetch(dbUrl + "getmatchdata/" + shortcut + "/" + season)`
   - If `!response.ok` → **skip silently** (`continue`).
   - Parse JSON; if empty or falsy → **skip silently**.
   - Pass raw JSON to `processData(jsonData, tempLeague, season)` (see `PROCESSDATA-LOGIC.MD`).
   - Push resulting `SeasonData` into the results array.
   - Any thrown error → **skip silently** (`catch { continue }`).
5. Return `SeasonData[]` — one entry per season with data available.

### 2.5 `getCurrentMatchday(params)` — current matchday

1. Find the country by `internalURL`, then the league by `shortcut`.
2. If league not found → return `null`.
3. `fetch(dbUrl + "getcurrentgroup/" + league)` → `.json()` → return.

⚠️ No error handling here: if the response is not OK or returns nothing (e.g. no current matchday exists), `.json()` may throw or return unexpected data — this would break page generation for that route.

### 2.6 Page component flow

```
League(props)
  ├── params = await props.params                     // { country, league }
  ├── data           = await getLeagueData(params)    // SeasonData[] from API
  ├── currentMatchday = await getCurrentMatchday(params)
  └── <LeagueComponent data={data} currentMatchday={currentMatchday} />
```

### 2.7 URL routing

- Route params: `params.country` = `Country.internalURL` (e.g. `de`), `params.league` = `LeagueConfig.shortcut` (e.g. `bl1`).
- Note: the route is `/[country]/[league]` — `season` is produced by `generateStaticParams()` but is **not** part of the route path; all seasons of a league are fetched and rendered on one page (the season selector is presumably handled client-side in `LeagueComponent`).

### 2.8 Related files

| File | Role |
|------|------|
| `src/lib/leagues.tsx` | League/country config incl. `dbUrl` (data source in §1) |
| `src/app/[country]/[league]/page.tsx` | API calls, season loop, page entry (§2) |
| `src/lib/processData.tsx` | Transforms raw API JSON into `SeasonData` (tables per matchday) |
| `src/lib/fetchData.tsx` | Generic fetch wrapper — **currently unused** (dead code) |
| `src/types/types.tsx` | `Country`, `LeagueConfig`, `SeasonData` type definitions |