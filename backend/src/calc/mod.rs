//! Pure calculation functions (M2 ports `processData` here).
//!
//! The season-enumeration rule (API-CONNECTION doc §2.3) lives here first,
//! because it must be a pure, time-injectable function with boundary tests
//! (SETUP-PREREQUISITES §4.3): the TS version reads the wall clock directly.

/// August rule: month >= 8 -> current year counts as the (new) season's start
/// year, otherwise the previous year is the latest.
pub fn max_season_year(month: u32, year: i32) -> i32 {
    if month >= 8 {
        year
    } else {
        year - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}