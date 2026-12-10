//! Env-based configuration.
//!
//! Env var names and defaults match the root `.env.example` exactly
//! (SETUP-PREREQUISITES §3.2). Compose passes the same vars through.

#[derive(Debug, Clone)]
pub struct Config {
    pub database_path: String,
    pub sync_interval_secs: u64,
    pub listen_addr: String,
}

impl Config {
    pub fn from_env() -> Self {
        let vars: Vec<(String, String)> = std::env::vars().collect();
        Self::from_map(vars.iter().map(|(k, v)| (k.as_str(), v.as_str())))
    }

    fn from_map<'a>(mut vars: impl Iterator<Item = (&'a str, &'a str)>) -> Self {
        let mut get = |key: &str| vars.find(|(k, _)| *k == key).map(|(_, v)| v.to_string());

        Self {
            database_path: get("DATABASE_PATH").unwrap_or_else(|| "/data/leagues.db".to_string()),
            sync_interval_secs: parse_interval(
                get("SYNC_INTERVAL").as_deref().map(|s| s.to_string()),
            ),
            listen_addr: get("LISTEN_ADDR").unwrap_or_else(|| "0.0.0.0:8080".to_string()),
        }
    }
}

fn parse_interval(raw: Option<String>) -> u64 {
    raw.and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(900)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(vars: &[(&str, &str)]) -> Config {
        Config::from_map(vars.iter().copied())
    }

    #[test]
    fn defaults_match_env_example() {
        let c = cfg(&[]);
        assert_eq!(c.database_path, "/data/leagues.db");
        assert_eq!(c.sync_interval_secs, 900);
        assert_eq!(c.listen_addr, "0.0.0.0:8080");
    }

    #[test]
    fn env_overrides_win() {
        let c = cfg(&[
            ("DATABASE_PATH", "/tmp/x.db"),
            ("SYNC_INTERVAL", "60"),
            ("LISTEN_ADDR", "127.0.0.1:9999"),
        ]);
        assert_eq!(c.database_path, "/tmp/x.db");
        assert_eq!(c.sync_interval_secs, 60);
        assert_eq!(c.listen_addr, "127.0.0.1:9999");
    }

    #[test]
    fn invalid_interval_falls_back_to_default() {
        assert_eq!(parse_interval(Some("abc".into())), 900);
        assert_eq!(parse_interval(None), 900);
        assert_eq!(parse_interval(Some("42".into())), 42);
    }
}