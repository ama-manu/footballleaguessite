# Possible duplicate teams

Source: `teams` / `season_teams` tables in the live SQLite DB (docker volume `league-data`), checked 2026-12-18.
Each pair below is the same club under two different OpenLigaDB `team_id`s. In every pair, the seasons
don't overlap, and each ID fills gaps in the other's history.

| Club | team_id A (name, seasons) | team_id B (name, seasons) |
|------|---------------------------|---------------------------|
| Borussia Dortmund II | 187 "Borussia Dortmund II": bl3 2009, 2014, 2021, 2022 | 1714 "Borussia Dortmund II": bl3 2012, 2013, 2023, 2024 |
| Erzgebirge Aue | 66 "Erzgebirge Aue": bl2/bl3 2006–2011, 2014–2025 | 1067 "FC Erzgebirge Aue": bl2 2012, 2013 |
| Rot-Weiß Erfurt | 176 "FC Rot-Weiß Erfurt": bl3 2008–2011, 2014–2017 | 2111 "Rot-Weiß Erfurt": bl3 2012, 2013 |
| Fortuna Köln | 1718 "Fortuna Köln": bl3 2015–2018, 2026 | 1730 "SC Fortuna Köln": bl3 2014 |
| TSG Hoffenheim | 175 "TSG Hoffenheim": bl1 2008–2010, 2012, 2014–2026 | 123 "TSG 1899 Hoffenheim": bl2 2007, bl1 2011, 2013 |
| Würzburger Kickers | 398 "Würzburger Kickers": 2015–2019, 2026 | 4437 "Würzburger Kickers": bl2 2020, bl3 2021 |

## Not duplicates (checked)

- Reserve teams are separate clubs: Mainz 05 II, Bayern München II, Hannover 96 II, SC Freiburg II,
  VfB Stuttgart II, Werder Bremen II, TSG 1899 Hoffenheim II (id 2396).
- Viktoria Köln (2199) and FC Viktoria 1889 Berlin (4597) are different clubs.
