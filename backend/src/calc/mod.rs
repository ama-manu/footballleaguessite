//! Pure calculation functions — port of the legacy `processData`
//! (plan/PROCESSDATA-LOGIC.MD) with the bug fixes of REBUILD-PLAN §5.
//!
//! No I/O and no wall clock: sync supplies the matches (from the fresh
//! response or from stored raw data), the season's team names and whether a
//! newer season exists.

use std::cmp::Ordering;
use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};

/// Version of the calc output. Bump on EVERY change that alters computed
/// tables/flags: sync recomputes all seasons stored with an older version
/// from their raw data (REBUILD-PLAN §4).
pub const CALC_VERSION: i64 = 1;

/// Number of most recent results in `form` (REBUILD-PLAN §5, decided
/// 2026-12-17: last 5 in matchday order, oldest first).
pub const FORM_LEN: usize = 5;

const FINAL_RESULT_NAME: &str = "Endergebnis";
const ROUND_GROUP_MARKER: &str = "Spieltag";

// ---------------------------------------------------------------------------
// Season enumeration (API-CONNECTION doc §2.3 + REBUILD-PLAN §4 June probe)
// ---------------------------------------------------------------------------

/// August rule: month >= 8 -> current year counts as the (new) season's start
/// year, otherwise the previous year is the latest.
pub fn max_season_year(month: u32, year: i32) -> i32 {
    if month >= 8 {
        year
    } else {
        year - 1
    }
}

/// Seasons to sync for a league on `today`: the guaranteed range
/// `start_year ..= max_season_year`, plus (June/July only) the current year
/// as a probe season, included only if getmatchdata returns matches.
pub fn season_plan(start_year: i32, today: NaiveDate) -> (Vec<i32>, Option<i32>) {
    let max = max_season_year(today.month(), today.year());
    let guaranteed = (start_year..=max).collect();
    let probe = (6..=7).contains(&today.month()).then_some(today.year());
    (guaranteed, probe)
}

// ---------------------------------------------------------------------------
// Input / output types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct CalcResult {
    pub name: String,
    pub points_team1: i64,
    pub points_team2: i64,
}

#[derive(Debug, Clone)]
pub struct CalcMatch {
    /// group.groupOrderID
    pub matchday: i64,
    pub group_name: String,
    pub team1_id: i64,
    pub team2_id: i64,
    pub finished: bool,
    pub results: Vec<CalcResult>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRow {
    pub team_id: i64,
    pub position: i64,
    /// previous position - current position; None on matchday 1 or when the
    /// team was absent from the previous table.
    pub position_change: Option<i64>,
    pub played: i64,
    pub won: i64,
    pub drawn: i64,
    pub lost: i64,
    pub goals_for: i64,
    pub goals_against: i64,
    pub points: i64,
    /// Last FORM_LEN results, oldest first, e.g. "WWDLW".
    pub form: String,
}

#[derive(Debug, Clone)]
pub struct MatchdayOut {
    pub matchday: i64,
    pub is_finished: bool,
    pub table: Vec<TableRow>,
}

#[derive(Debug, Clone)]
pub struct SeasonOut {
    pub matchdays: Vec<MatchdayOut>,
    pub matchday_count: i64,
    pub is_started: bool,
    pub is_complete: bool,
    /// A finished "Spieltag" match has no "Endergebnis" result (fix #2).
    pub missing_results: bool,
    pub data_incomplete: bool,
}

/// data_incomplete (REBUILD-PLAN §5). Separate so sync's league-wide flag
/// pass can re-evaluate it when the season set changes, without a recompute.
pub fn data_incomplete(is_complete: bool, missing_results: bool, has_newer_season: bool) -> bool {
    missing_results || (has_newer_season && !is_complete)
}

// ---------------------------------------------------------------------------
// Name collation (JS localeCompare-compatible for the configured leagues)
// ---------------------------------------------------------------------------

/// Sort key for the name tie-break: leading "1. "-style prefix stripped,
/// lowercased, accents folded (ä->a, ß->ss, ...).
pub fn name_sort_key(name: &str) -> String {
    let trimmed = strip_number_prefix(name);
    let mut out = String::with_capacity(trimmed.len());
    for c in trimmed.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' | 'á' | 'à' | 'â' | 'ã' | 'å' => out.push('a'),
            'ö' | 'ó' | 'ò' | 'ô' | 'õ' | 'ø' => out.push('o'),
            'ü' | 'ú' | 'ù' | 'û' => out.push('u'),
            'é' | 'è' | 'ê' | 'ë' => out.push('e'),
            'í' | 'ì' | 'î' | 'ï' => out.push('i'),
            'ç' | 'ć' | 'č' => out.push('c'),
            'ñ' | 'ń' => out.push('n'),
            'š' | 'ś' => out.push('s'),
            'ž' | 'ź' | 'ż' => out.push('z'),
            'ß' => out.push_str("ss"),
            c => out.push(c),
        }
    }
    out
}

/// `name.replace(/^\d+\.\s*/, "")`
fn strip_number_prefix(name: &str) -> &str {
    let digits = name.len() - name.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0 && name[digits..].starts_with('.') {
        name[digits + 1..].trim_start()
    } else {
        name
    }
}

// ---------------------------------------------------------------------------
// Season computation
// ---------------------------------------------------------------------------

#[derive(Default, Clone)]
struct Stats {
    played: i64,
    won: i64,
    drawn: i64,
    lost: i64,
    goals_for: i64,
    goals_against: i64,
    form: Vec<u8>,
}

impl Stats {
    fn points(&self) -> i64 {
        self.won * 3 + self.drawn
    }
    fn record(&mut self, gf: i64, ga: i64) {
        self.played += 1;
        self.goals_for += gf;
        self.goals_against += ga;
        match gf.cmp(&ga) {
            Ordering::Greater => {
                self.won += 1;
                self.form.push(b'W');
            }
            Ordering::Equal => {
                self.drawn += 1;
                self.form.push(b'D');
            }
            Ordering::Less => {
                self.lost += 1;
                self.form.push(b'L');
            }
        }
    }
}

fn final_result(m: &CalcMatch) -> Option<&CalcResult> {
    m.results.iter().find(|r| r.name == FINAL_RESULT_NAME)
}

/// Compute every matchday table and the season flags.
///
/// `team_names`: the season's snapshot names (season_teams); a team without
/// an entry sorts by empty name (then team_id).
pub fn compute_season(
    matches: &[CalcMatch],
    team_names: &HashMap<i64, String>,
    has_newer_season: bool,
) -> SeasonOut {
    let rounds: Vec<&CalcMatch> = matches
        .iter()
        .filter(|m| m.group_name.contains(ROUND_GROUP_MARKER))
        .collect();

    let matchday_count = rounds.iter().map(|m| m.matchday).max().unwrap_or(0).max(0);
    let is_started = rounds.iter().any(|m| m.finished);
    let is_complete = !rounds.is_empty() && rounds.iter().all(|m| m.finished);
    let mut missing_results = false;

    let sort_keys: HashMap<i64, String> =
        team_names.iter().map(|(id, n)| (*id, name_sort_key(n))).collect();
    let empty = String::new();

    let mut by_md: HashMap<i64, Vec<&CalcMatch>> = HashMap::new();
    for m in &rounds {
        by_md.entry(m.matchday).or_default().push(m);
    }

    let mut stats: HashMap<i64, Stats> = HashMap::new();
    let mut prev_positions: Option<HashMap<i64, i64>> = None;
    let mut matchdays = Vec::with_capacity(matchday_count as usize);

    for md in 1..=matchday_count {
        let md_matches = by_md.get(&md).map(Vec::as_slice).unwrap_or(&[]);
        for m in md_matches {
            // Every team that appears is in the table from now on, even
            // before its first finished match (fix #3: never dropped).
            stats.entry(m.team1_id).or_default();
            stats.entry(m.team2_id).or_default();
            if !m.finished {
                continue;
            }
            let Some(r) = final_result(m) else {
                // Fix #2: no played increment without a resolvable result.
                tracing::warn!(
                    "finished match {} vs {} (matchday {md}) has no {FINAL_RESULT_NAME} result",
                    m.team1_id,
                    m.team2_id
                );
                missing_results = true;
                continue;
            };
            stats.get_mut(&m.team1_id).unwrap().record(r.points_team1, r.points_team2);
            stats.get_mut(&m.team2_id).unwrap().record(r.points_team2, r.points_team1);
        }

        let mut rows: Vec<(i64, &Stats)> = stats.iter().map(|(id, s)| (*id, s)).collect();
        rows.sort_by(|(ia, a), (ib, b)| {
            b.points()
                .cmp(&a.points())
                .then_with(|| (b.goals_for - b.goals_against).cmp(&(a.goals_for - a.goals_against)))
                .then_with(|| b.goals_for.cmp(&a.goals_for))
                .then_with(|| {
                    let ka = sort_keys.get(ia).unwrap_or(&empty);
                    let kb = sort_keys.get(ib).unwrap_or(&empty);
                    ka.cmp(kb)
                })
                .then_with(|| ia.cmp(ib))
        });

        let table: Vec<TableRow> = rows
            .iter()
            .enumerate()
            .map(|(i, (id, s))| {
                let position = i as i64 + 1;
                let position_change = prev_positions
                    .as_ref()
                    .and_then(|p| p.get(id))
                    .map(|prev| prev - position);
                let form_start = s.form.len().saturating_sub(FORM_LEN);
                TableRow {
                    team_id: *id,
                    position,
                    position_change,
                    played: s.played,
                    won: s.won,
                    drawn: s.drawn,
                    lost: s.lost,
                    goals_for: s.goals_for,
                    goals_against: s.goals_against,
                    points: s.points(),
                    form: String::from_utf8_lossy(&s.form[form_start..]).into_owned(),
                }
            })
            .collect();

        prev_positions = Some(table.iter().map(|r| (r.team_id, r.position)).collect());
        matchdays.push(MatchdayOut {
            matchday: md,
            is_finished: !md_matches.is_empty() && md_matches.iter().all(|m| m.finished),
            table,
        });
    }

    SeasonOut {
        matchdays,
        matchday_count,
        is_started,
        is_complete,
        missing_results,
        data_incomplete: data_incomplete(is_complete, missing_results, has_newer_season),
    }
}

#[cfg(test)]
mod tests;
