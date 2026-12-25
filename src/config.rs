use anyhow::{Context, Result};
use config::{File, FileFormat};
use directories::ProjectDirs;
use std::path::PathBuf;

#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub url: Option<String>,
    pub user: Option<String>,
}

impl Config {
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
