use anyhow::{Context, Result};
use serde::Deserialize;
#[derive(Deserialize)]
pub struct Config { pub owner: String, pub repo: String, pub port: u16 }
impl Config {
    pub fn load() -> Result<Self> {
        let s = std::fs::read_to_string("ccenter.toml").context("read ccenter.toml")?;
        Ok(toml::from_str(&s)?)
    }
    pub fn origin(&self) -> String { format!("https://{}.github.io", self.owner) }
    pub fn site(&self)   -> String { format!("https://{}.github.io/{}/", self.owner, self.repo) }
}
