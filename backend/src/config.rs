use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::PathBuf;
#[derive(Deserialize)]
pub struct Config { pub owner: String, pub repo: String, pub port: u16 }
impl Config {
    pub fn load() -> Result<Self> {
        let s = std::fs::read_to_string("ccenter.toml").context("read ccenter.toml")?;
        let cfg: Config = toml::from_str(&s)?; validate(&cfg)?; Ok(cfg)
    }
    pub fn origin(&self) -> String { format!("https://{}.github.io", self.owner) }
    pub fn site(&self)   -> String { format!("https://{}.github.io/{}/", self.owner, self.repo) }
}
pub fn state_dir() -> PathBuf {
    std::env::var_os("CCENTER_STATE_DIR").filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}
pub fn state_path(name: &str) -> PathBuf {
    state_dir().join(name)
}
pub fn parse_hash(raw: &str) -> Option<String> {
    let t = raw.trim();
    if !t.is_empty() && t.len() <= 64 && t.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(t.to_ascii_lowercase())
    } else {
        None
    }
}
pub fn app_hash() -> String {
    if let Ok(env_h) = std::env::var("CCENTER_APP_HASH") {
        if let Some(h) = parse_hash(&env_h) {
            return h;
        }
    }
    if let Ok(file_h) = std::fs::read_to_string(state_path("version.hash")) {
        if let Some(h) = parse_hash(&file_h) {
            return h;
        }
    }
    if let Ok(exe) = std::env::current_exe().and_then(std::fs::read) {
        let digest = sodiumoxide::crypto::hash::hash(&exe);
        return digest.as_ref().iter().take(8).map(|b| format!("{b:02x}")).collect();
    }
    "0000000000000000".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_and_site_format() {
        let cfg = Config { owner: "alice".into(), repo: "demo".into(), port: 8080 };
        assert_eq!(cfg.origin(), "https://alice.github.io");
        assert_eq!(cfg.site(), "https://alice.github.io/demo/");
    }

    #[test]
    fn state_path_joins_name() {
        let p = state_path("chat_state.zst");
        assert!(p.ends_with("chat_state.zst"));
    }

    #[test]
    fn toml_parse_valid_and_invalid() {
        let ok: Config = toml::from_str("owner = \"o\"\nrepo = \"r\"\nport = 9090\n").unwrap();
        assert_eq!(ok.port, 9090);
        assert!(toml::from_str::<Config>("owner = \"o\"\n").is_err());
        assert!(toml::from_str::<Config>("owner = \"o\"\nrepo = \"r\"\nport = \"bad\"\n").is_err());
    }

    #[test]
    fn parse_hash_accepts_hex_and_rejects_bad() {
        assert_eq!(parse_hash(" 1D40A42C89A8AE2C \n"), Some("1d40a42c89a8ae2c".into()));
        assert_eq!(parse_hash(""), None);
        assert_eq!(parse_hash("not-hex!"), None);
        assert_eq!(parse_hash(&"a".repeat(65)), None);
    }
}

pub fn validate(c: &Config) -> Result<()> {
    let ok = |v: &str| !v.is_empty() && v.len() <= 64
        && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.');
    anyhow::ensure!(ok(&c.owner), "ccenter.toml: invalid owner");
    anyhow::ensure!(ok(&c.repo), "ccenter.toml: invalid repo");
    Ok(())
}

#[cfg(test)]
mod fixes_tests {
    use super::*;
    fn cfg(o: &str, r: &str) -> Config { Config { owner: o.into(), repo: r.into(), port: 8080 } }
    #[test] fn validate_accepts_good() { assert!(validate(&cfg("kind-hydra", "ccenter")).is_ok()); }
    #[test] fn validate_rejects_bad_owner() {
        for o in ["", "a b", "x\ny", "é", "a/b", &"x".repeat(65)] {
            assert!(validate(&cfg(o, "r")).is_err(), "owner {o:?}");
        }
    }
    #[test] fn validate_rejects_bad_repo() {
        for r in ["", "a\rb", "a\"b", &"x".repeat(65)] {
            assert!(validate(&cfg("o", r)).is_err(), "repo {r:?}");
        }
    }
    #[test] fn parse_hash_regress() {
        assert_eq!(parse_hash(" DEADBEEF ").unwrap(), "deadbeef");
        assert!(parse_hash("").is_none());
        assert!(parse_hash(&"a".repeat(65)).is_none());
        assert!(parse_hash("zz").is_none());
    }
}
