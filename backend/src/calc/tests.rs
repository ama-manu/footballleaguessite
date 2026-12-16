use super::*;
use crate::openligadb::{parse_matches, season_teams};

// --- helpers ---------------------------------------------------------------

fn res(name: &str, a: i64, b: i64) -> CalcResult {
    CalcResult { name: name.into(), points_team1: a, points_team2: b }
}

fn m(md: i64, t1: i64, t2: i64, score: Option<(i64, i64)>) -> CalcMatch {
    CalcMatch {
        matchday: md,
        group_name: format!("{md}. Spieltag"),
        team1_id: t1,
        team2_id: t2,
        finished: score.is_some(),
        results: score.map(|(a, b)| vec![res("Endergebnis", a, b)]).unwrap_or_default(),
    }
}

fn names(pairs: &[(i64, &str)]) -> HashMap<i64, String> {
    pairs.iter().map(|(id, n)| (*id, n.to_string())).collect()
}

fn order(t: &[TableRow]) -> Vec<i64> {
    t.iter().map(|r| r.team_id).collect()
}

fn row(t: &[TableRow], id: i64) -> &TableRow {
    t.iter().find(|r| r.team_id == id).unwrap()
}

// --- season enumeration ----------------------------------------------------

#[test]
fn july_31_belongs_to_previous_season() {
    assert_eq!(max_season_year(7, 2026), 2025);
}

#[test]
fn august_1_belongs_to_current_season() {
    assert_eq!(max_season_year(8, 2026), 2026);
}

#[test]
fn january_is_previous_year() {
    assert_eq!(max_season_year(1, 2026), 2025);
}

#[test]
fn december_is_current_year() {
    assert_eq!(max_season_year(12, 2026), 2026);
}

#[test]
fn season_plan_june_probe() {
    let d = |y, mo, da| NaiveDate::from_ymd_opt(y, mo, da).unwrap();
    assert_eq!(season_plan(2023, d(2026, 5, 31)), (vec![2023, 2024, 2025], None));
    assert_eq!(season_plan(2023, d(2026, 6, 1)), (vec![2023, 2024, 2025], Some(2026)));
    assert_eq!(season_plan(2023, d(2026, 7, 31)), (vec![2023, 2024, 2025], Some(2026)));
    assert_eq!(season_plan(2023, d(2026, 8, 1)), (vec![2023, 2024, 2025, 2026], None));
}

// --- name collation --------------------------------------------------------

#[test]
fn spvgg_sorts_before_sv_like_locale_compare() {
    assert!(name_sort_key("SpVgg Greuther Fürth") < name_sort_key("SV Darmstadt 98"));
    // plain byte order gets this wrong ('V' < 'p'):
    assert!("SV Darmstadt 98" < "SpVgg Greuther Fürth");
}

#[test]
fn umlauts_fold_to_base_letters() {
    // "Fürth" ~ "Furth": ü folds to u, so it sorts before "Fv..." and after "Fa..."
    assert!(name_sort_key("Fürth") < name_sort_key("Fv"));
    assert!(name_sort_key("Fürth") > name_sort_key("Fa"));
    assert_eq!(name_sort_key("Mönchengladbach"), "monchengladbach");
    assert_eq!(name_sort_key("Preußen Münster"), "preussen munster");
}

#[test]
fn number_prefix_is_stripped() {
    assert_eq!(name_sort_key("1. FC Köln"), "fc koln");
    assert_eq!(name_sort_key("1.FC Nürnberg"), "fc nurnberg");
    assert_eq!(name_sort_key("1860 München"), "1860 munchen");
    assert_eq!(name_sort_key("FC 1. Spieltag"), "fc 1. spieltag");
}

// --- table rules -----------------------------------------------------------

#[test]
fn sort_tie_breaks() {
    // 1 and 2 win 2:0 (same pts/gd/gf) -> name; 3 and 4 lose 0:2 -> name.
    let ms = vec![m(1, 1, 3, Some((2, 0))), m(1, 2, 4, Some((2, 0)))];
    let n = names(&[(1, "SV Darmstadt 98"), (2, "SpVgg Greuther Fürth"), (3, "Zeta"), (4, "Alpha")]);
    let out = compute_season(&ms, &n, false);
    assert_eq!(order(&out.matchdays[0].table), vec![2, 1, 4, 3]);
}

#[test]
fn goal_difference_then_goals_for() {
    let ms = vec![
        m(1, 1, 2, Some((3, 1))), // 1: gd +2, gf 3
        m(1, 3, 4, Some((2, 0))), // 3: gd +2, gf 2
        m(1, 5, 6, Some((1, 0))), // 5: gd +1
    ];
    let n = names(&[(1, "Z"), (3, "A"), (5, "A"), (2, "B"), (4, "C"), (6, "D")]);
    let out = compute_season(&ms, &n, false);
    assert_eq!(&order(&out.matchdays[0].table)[..3], &[1, 3, 5]);
}

#[test]
fn team_id_is_final_tie_break() {
    // Names equal after folding -> team_id decides.
    let ms = vec![m(1, 9, 7, Some((1, 1))), m(1, 3, 5, Some((1, 1)))];
    let n = names(&[(9, "Fürth"), (7, "FURTH"), (3, "furth"), (5, "Fürth")]);
    let out = compute_season(&ms, &n, false);
    assert_eq!(order(&out.matchdays[0].table), vec![3, 5, 7, 9]);
}

#[test]
fn points_and_chaining() {
    let ms = vec![
        m(1, 1, 2, Some((2, 1))),
        m(2, 2, 1, Some((0, 0))),
        m(3, 1, 2, Some((0, 3))),
    ];
    let out = compute_season(&ms, &names(&[(1, "A"), (2, "B")]), false);
    let t3 = &out.matchdays[2].table;
    let a = row(t3, 1);
    assert_eq!((a.played, a.won, a.drawn, a.lost, a.goals_for, a.goals_against, a.points), (3, 1, 1, 1, 2, 4, 4));
    let b = row(t3, 2);
    assert_eq!((b.played, b.won, b.drawn, b.lost, b.goals_for, b.goals_against, b.points), (3, 1, 1, 1, 4, 2, 4));
    assert_eq!(a.form, "WDL");
    assert_eq!(b.form, "LDW");
    assert_eq!(order(t3), vec![2, 1]);
}

#[test]
fn form_keeps_last_five_oldest_first() {
    let scores = [(1, 0), (0, 1), (1, 1), (2, 0), (2, 0), (0, 3), (1, 1)];
    let ms: Vec<_> = scores.iter().enumerate().map(|(i, s)| m(i as i64 + 1, 1, 2, Some(*s))).collect();
    let out = compute_season(&ms, &names(&[(1, "A"), (2, "B")]), false);
    // full: W L D W W L D -> last 5: D W W L D
    assert_eq!(row(&out.matchdays[6].table, 1).form, "DWWLD");
    assert_eq!(row(&out.matchdays[1].table, 1).form, "WL");
}

#[test]
fn position_change() {
    let ms = vec![
        m(1, 1, 2, Some((1, 0))),
        m(2, 2, 1, Some((3, 0))),
    ];
    let out = compute_season(&ms, &names(&[(1, "A"), (2, "B")]), false);
    assert!(out.matchdays[0].table.iter().all(|r| r.position_change.is_none()));
    assert_eq!(row(&out.matchdays[1].table, 2).position_change, Some(1));
    assert_eq!(row(&out.matchdays[1].table, 1).position_change, Some(-1));
}

#[test]
fn team_absent_from_previous_table_is_kept() {
    // Fix #3: team 3 first appears on matchday 2.
    let ms = vec![m(1, 1, 2, Some((1, 0))), m(2, 1, 3, Some((0, 2)))];
    let out = compute_season(&ms, &names(&[(1, "A"), (2, "B"), (3, "C")]), false);
    let t2 = &out.matchdays[1].table;
    assert_eq!(t2.len(), 3);
    assert_eq!(row(t2, 3).position_change, None);
    assert_eq!(row(t2, 3).points, 3);
}

#[test]
fn spieltag_filter_drops_relegation_groups() {
    let mut playoff = m(35, 1, 2, Some((5, 0)));
    playoff.group_name = "Relegation, Hinspiel".into();
    let ms = vec![m(1, 1, 2, Some((0, 1))), playoff];
    let out = compute_season(&ms, &names(&[(1, "A"), (2, "B")]), false);
    assert_eq!(out.matchday_count, 1);
    assert_eq!(row(&out.matchdays[0].table, 1).points, 0);
}

#[test]
fn final_score_by_name_with_inverted_order_and_type_zero() {
    // bl1 2003 / 2008 style: Endergebnis listed first (order 1), halftime
    // second (order 2); resultTypeID is irrelevant (not part of the input).
    let mut x = m(1, 1, 2, None);
    x.finished = true;
    x.results = vec![res("Endergebnis", 3, 2), res("Halbzeit", 0, 2)];
    let mut y = m(1, 3, 4, None);
    y.finished = true;
    y.results = vec![res("Endergebnis", 1, 1), res("Halbzeitergebnis", 1, 0)];
    let out = compute_season(&[x, y], &names(&[(1, "A"), (2, "B"), (3, "C"), (4, "D")]), false);
    let t = &out.matchdays[0].table;
    assert_eq!((row(t, 1).goals_for, row(t, 1).goals_against, row(t, 1).points), (3, 2, 3));
    assert_eq!((row(t, 3).goals_for, row(t, 3).points), (1, 1));
}

#[test]
fn halftime_only_on_unfinished_match_is_ignored() {
    let mut x = m(1, 1, 2, None);
    x.results = vec![res("Halbzeit", 1, 0)];
    let out = compute_season(&[x], &names(&[(1, "A"), (2, "B")]), false);
    assert_eq!(row(&out.matchdays[0].table, 1).played, 0);
    assert!(!out.missing_results);
}

#[test]
fn finished_without_final_result_is_not_counted() {
    // Fix #2.
    let mut x = m(1, 1, 2, None);
    x.finished = true;
    x.results = vec![res("Halbzeit", 1, 0)];
    let out = compute_season(&[x], &names(&[(1, "A"), (2, "B")]), false);
    assert_eq!(row(&out.matchdays[0].table, 1).played, 0);
    assert!(out.missing_results);
    assert!(out.data_incomplete);
}

#[test]
fn completion_flags() {
    let n = names(&[(1, "A"), (2, "B"), (3, "C"), (4, "D")]);
    // nothing played
    let out = compute_season(&[m(1, 1, 2, None), m(2, 2, 1, None)], &n, false);
    assert!(!out.is_started && !out.is_complete);
    assert!(out.matchdays.iter().all(|d| !d.is_finished));
    // partially played
    let out = compute_season(&[m(1, 1, 2, Some((1, 0))), m(1, 3, 4, None), m(2, 2, 1, None)], &n, false);
    assert!(out.is_started && !out.is_complete);
    assert!(!out.matchdays[0].is_finished);
    // fully played
    let out = compute_season(&[m(1, 1, 2, Some((1, 0))), m(2, 2, 1, Some((1, 0)))], &n, false);
    assert!(out.is_started && out.is_complete);
    assert!(out.matchdays.iter().all(|d| d.is_finished));
    // no matches at all
    let out = compute_season(&[], &n, false);
    assert!(!out.is_started && !out.is_complete);
    assert_eq!(out.matchday_count, 0);
}

#[test]
fn empty_matchday_is_not_finished_and_copies_table() {
    let ms = vec![m(1, 1, 2, Some((1, 0))), m(3, 2, 1, Some((1, 0)))];
    let out = compute_season(&ms, &names(&[(1, "A"), (2, "B")]), false);
    assert_eq!(out.matchday_count, 3);
    assert!(!out.matchdays[1].is_finished);
    assert_eq!(out.matchdays[1].table, {
        let mut t = out.matchdays[0].table.clone();
        t.iter_mut().for_each(|r| r.position_change = Some(0));
        t
    });
}

#[test]
fn data_incomplete_rule() {
    assert!(!data_incomplete(false, false, false)); // running season
    assert!(data_incomplete(false, false, true)); // newer season exists
    assert!(!data_incomplete(true, false, true)); // complete
    assert!(data_incomplete(true, true, false)); // missing results
}

// --- fixture checks (real data) --------------------------------------------

fn fixture_season(name: &str) -> (Vec<CalcMatch>, HashMap<i64, String>) {
    let body = std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let raw = parse_matches(&body).unwrap();
    let names = season_teams(&raw).into_iter().map(|t| (t.team_id, t.team_name)).collect();
    (raw.iter().map(|r| r.to_calc()).collect(), names)
}

#[test]
fn bl1_2008_uses_endergebnis_and_drops_relegation() {
    let (ms, n) = fixture_season("matchdata_bl1_2008.json");
    let out = compute_season(&ms, &n, true);
    assert_eq!(out.matchday_count, 34);
    assert!(out.is_complete && !out.data_incomplete && !out.missing_results);
    let last = &out.matchdays[33].table;
    assert_eq!(last.len(), 18);
    assert!(last.iter().all(|r| r.played == 34));
    // Total goals for == total goals against, and points total consistent.
    let gf: i64 = last.iter().map(|r| r.goals_for).sum();
    let ga: i64 = last.iter().map(|r| r.goals_against).sum();
    assert_eq!(gf, ga);
    // 2008/09 champion: VfL Wolfsburg, 69 points, goals 80:41.
    let top = &last[0];
    assert_eq!(n[&top.team_id], "VfL Wolfsburg");
    assert_eq!((top.points, top.goals_for, top.goals_against), (69, 80, 41));
}

#[test]
fn bl1_2003_is_flagged_incomplete() {
    let (ms, n) = fixture_season("matchdata_bl1_2003.json");
    let out = compute_season(&ms, &n, true);
    assert!(out.is_started && !out.is_complete);
    assert!(out.missing_results, "one finished match has no Endergebnis");
    assert!(out.data_incomplete);
}

// --- golden diff against the legacy TS output ------------------------------

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Golden {
    is_complete: bool,
    matchdays: Vec<GoldenMatchday>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenMatchday {
    matchday_number: i64,
    is_finished: bool,
    table: Vec<GoldenRow>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenRow {
    position: i64,
    position_change: Option<String>,
    team: GoldenTeam,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenTeam {
    team_id: i64,
    team_name: String,
    matches_played: i64,
    wins: i64,
    draws: i64,
    losses: i64,
    goals_for: i64,
    goals_against: i64,
    points: i64,
    form: Vec<String>,
}

fn check_golden(league: &str, season: i32) {
    let (ms, n) = fixture_season(&format!("matchdata_{league}_{season}.json"));
    let path = format!("{}/tests/goldens/{league}_{season}.json", env!("CARGO_MANIFEST_DIR"));
    let golden: Golden = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    // has_newer_season only affects data_incomplete, not part of the goldens.
    let out = compute_season(&ms, &n, false);

    assert_eq!(out.is_complete, golden.is_complete, "{league} {season} isComplete");
    assert_eq!(out.matchdays.len(), golden.matchdays.len(), "{league} {season} matchday count");
    for (got, want) in out.matchdays.iter().zip(&golden.matchdays) {
        let ctx = format!("{league} {season} md {}", want.matchday_number);
        assert_eq!(got.matchday, want.matchday_number, "{ctx}");
        assert_eq!(got.is_finished, want.is_finished, "{ctx} isFinished");
        assert_eq!(got.table.len(), want.table.len(), "{ctx} table size");
        for (g, w) in got.table.iter().zip(&want.table) {
            let rctx = format!("{ctx} pos {}", w.position);
            let t = &w.team;
            assert_eq!(g.position, w.position, "{rctx}");
            assert_eq!(g.team_id, t.team_id, "{rctx} team ({})", t.team_name);
            assert_eq!(n[&g.team_id], t.team_name, "{rctx} name");
            assert_eq!(
                (g.played, g.won, g.drawn, g.lost, g.goals_for, g.goals_against, g.points),
                (t.matches_played, t.wins, t.draws, t.losses, t.goals_for, t.goals_against, t.points),
                "{rctx} stats ({})",
                t.team_name
            );
            let want_sign = match w.position_change.as_deref() {
                Some("up") => -1, // legacy labels are inverted, see REBUILD-PLAN §13
                Some("down") => 1,
                _ => 0,
            };
            assert_eq!(g.position_change.unwrap_or(0).signum(), want_sign, "{rctx} position change");
            let start = t.form.len().saturating_sub(FORM_LEN);
            assert_eq!(g.form, t.form[start..].concat(), "{rctx} form (last {FORM_LEN})");
        }
    }
}

#[test]
fn golden_bl1_2025() {
    check_golden("bl1", 2025);
}
#[test]
fn golden_bl1_2026() {
    check_golden("bl1", 2026);
}
#[test]
fn golden_bl2_2025() {
    check_golden("bl2", 2025);
}
#[test]
fn golden_bl2_2026() {
    check_golden("bl2", 2026);
}
#[test]
fn golden_bl3_2025() {
    check_golden("bl3", 2025);
}
#[test]
fn golden_bl3_2026() {
    check_golden("bl3", 2026);
}
