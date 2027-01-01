use anyhow::{anyhow, Context, Result};
use config::{File, FileFormat};
use directories::ProjectDirs;
use std::path::{Path, PathBuf};

use crate::CompressionAlgorithm;

#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub url: Option<String>,
    pub user: Option<String>,
    pub compression: Option<CompressionAlgorithm>,
}

impl Config {
    pub const KEYS: &[&str] = &["url", "user", "compression"];

    pub fn path() -> Option<PathBuf> {
        ProjectDirs::from("", "esfalsa", "pallets")
            .map(|dirs| dirs.config_dir().join("config.toml"))
    }

    pub fn load() -> Result<Self> {
        Self::load_from_path(Self::path())
    }

    pub fn load_from_path(path: Option<PathBuf>) -> Result<Self> {
        let Some(path) = path else {
            return Ok(Self::default());
        };

        match std::fs::read_to_string(&path) {
            Ok(contents) => Self::from_toml(&contents)
                .with_context(|| format!("Failed to parse config file {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => {
                Err(e).with_context(|| format!("Failed to read config file {}", path.display()))
            }
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path().ok_or_else(|| anyhow!("Could not find valid config directory"))?;
        self.save_to_path(&path)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).with_context(|| {
                format!("Failed to create config directory {}", parent.display())
            })?;
        }

        let contents = toml::to_string_pretty(self)?;
        std::fs::write(path, contents)
            .with_context(|| format!("Failed to write config file {}", path.display()))
    }

    pub fn get(&self, key: &str) -> Result<Option<&str>> {
        match key {
            "url" => Ok(self.url.as_deref()),
            "user" => Ok(self.user.as_deref()),
            "compression" => Ok(self.compression.map(|c| c.as_str())),
            _ => Err(unknown_key(key)),
        }
    }

    pub fn set(&mut self, key: &str, value: String) -> Result<()> {
        let value = (!value.is_empty()).then_some(value);

        match key {
            "url" => self.url = value,
            "user" => self.user = value,
            "compression" => {
                self.compression = value
                    .map(|v| v.parse())
                    .transpose()
                    .map_err(anyhow::Error::msg)?;
            }
            _ => return Err(unknown_key(key)),
        }

        Ok(())
    }

    fn from_toml(contents: &str) -> Result<Self> {
        let mut config: Self = config::Config::builder()
            .add_source(File::from_str(contents, FileFormat::Toml))
            .build()?
            .try_deserialize()?;
        config.url = config.url.filter(|v| !v.is_empty());
        config.user = config.user.filter(|v| !v.is_empty());

        Ok(config)
    }
}

fn unknown_key(key: &str) -> anyhow::Error {
    anyhow!(
        "Unknown config key {key:?}; valid keys are: {}",
        Config::KEYS.join(", ")
    )
}
