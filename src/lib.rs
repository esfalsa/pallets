use std::fmt::Display;

mod client;
mod compression;
mod config;
mod dump_url;
mod manager;
mod symlink;

pub use client::{Client, DownloadedDump};
pub use compression::transcode_stream;
pub use config::Config;
pub use dump_url::DumpUrl;
pub use manager::Manager;

#[derive(PartialEq, Eq, PartialOrd, Ord, Debug, Clone, clap::ValueEnum)]
pub enum DumpType {
    Regions,
    Nations,
}

impl Display for DumpType {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Regions => write!(f, "regions"),
            Self::Nations => write!(f, "nations"),
        }
    }
}

/// The compression format used for a dump.
#[derive(
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Debug,
    Clone,
    Copy,
    clap::ValueEnum,
    serde::Deserialize,
    serde::Serialize,
)]
#[serde(rename_all = "lowercase")]
pub enum CompressionAlgorithm {
    Gzip,
    Zstd,
}

impl CompressionAlgorithm {
    pub const ALL: &[Self] = &[Self::Gzip, Self::Zstd];

    /// The file extension used for this compression format.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Gzip => "gz",
            Self::Zstd => "zst",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gzip => "gzip",
            Self::Zstd => "zstd",
        }
    }

    /// Whether `level` is a valid compression level for this algorithm.
    pub fn is_valid_level(self, level: i32) -> bool {
        match self {
            Self::Gzip => (1..=9).contains(&level),
            // zstd uses 0 to select its default level.
            Self::Zstd => zstd::compression_level_range().contains(&level),
        }
    }
}

impl Display for CompressionAlgorithm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for CompressionAlgorithm {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "gzip" => Ok(Self::Gzip),
            "zstd" => Ok(Self::Zstd),
            _ => Err(format!(
                "invalid compression algorithm {value:?}; expected gzip or zstd"
            )),
        }
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Dump {
    pub dump_type: DumpType,
    pub date: jiff::civil::Date,
    pub compression: CompressionAlgorithm,
}

pub enum DumpOrder {
    Ascending,
    Descending,
}
