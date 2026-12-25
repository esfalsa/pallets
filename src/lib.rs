use std::fmt::Display;

mod config;
mod dump_url;
mod manager;
mod symlink;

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
            DumpType::Regions => write!(f, "regions"),
            DumpType::Nations => write!(f, "nations"),
        }
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Dump {
    pub dump_type: DumpType,
    pub date: jiff::civil::Date,
}

pub enum DumpOrder {
    Ascending,
    Descending,
}
