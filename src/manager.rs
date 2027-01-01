use crate::{symlink, CompressionAlgorithm, Dump, DumpOrder, DumpType};

use anyhow::{anyhow, Context, Result};
use directories::ProjectDirs;
use jiff::civil::Date;
use regex::Regex;
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

pub struct Manager {
    directory: PathBuf,
}

impl Manager {
    pub fn new() -> Result<Self> {
        if let Some(project_dirs) = ProjectDirs::from("", "esfalsa", "pallets") {
            let directory = project_dirs.data_dir().join("dumps");
            std::fs::create_dir_all(&directory)?;
            Ok(Manager { directory })
        } else {
            Err(anyhow!("Could not find valid home directory path"))
        }
    }

    pub fn get_directory(&self) -> &PathBuf {
        &self.directory
    }

    pub fn get_dump_path(
        &self,
        dump_type: &DumpType,
        date: Date,
        compression: &CompressionAlgorithm,
    ) -> PathBuf {
        self.directory.join(format!(
            "{}-{}-xml.{}",
            date,
            dump_type,
            compression.extension()
        ))
    }

    pub fn get_existing_dump_path(&self, dump_type: &DumpType, date: Date) -> Option<PathBuf> {
        CompressionAlgorithm::ALL.iter().find_map(|compression| {
            let path = self.get_dump_path(dump_type, date, compression);
            path.exists().then_some(path)
        })
    }

    pub fn write_dump(
        &self,
        dump_type: &DumpType,
        date: Date,
        compression: CompressionAlgorithm,
        mut reader: impl Read,
    ) -> Result<()> {
        let path = self.get_dump_path(dump_type, date, &compression);
        let mut file = File::create(&path)
            .with_context(|| format!("Failed to create output file {}", path.display()))?;
        std::io::copy(&mut reader, &mut file)?;
        Ok(())
    }

    pub fn delete_dump(&self, dump_type: &DumpType, date: Date) -> Result<()> {
        for compression in CompressionAlgorithm::ALL.iter() {
            let dump_path = self.get_dump_path(dump_type, date, compression);
            if dump_path.exists() {
                std::fs::remove_file(dump_path)?;
            }
        }
        Ok(())
    }

    pub fn has_dump(&self, dump_type: &DumpType, date: Date) -> bool {
        self.get_existing_dump_path(dump_type, date).is_some()
    }

    pub fn list_dumps(&self) -> Result<impl Iterator<Item = Dump>> {
        let regex = Regex::new(
            r"^(?<date>\d{4}-\d{2}-\d{2})-(?<type>nations|regions)-xml\.(?<extension>gz|zst)$",
        )?;

        let file_names = self.directory.read_dir()?.filter_map(move |entry| {
            let Ok(entry) = entry else {
                return None;
            };

            let file_name = entry.file_name();
            let captures = regex.captures(file_name.to_str()?)?;

            let Ok(date) = Date::strptime("%Y-%m-%d", &captures["date"]) else {
                return None;
            };

            let dump_type = match &captures["type"] {
                "nations" => DumpType::Nations,
                "regions" => DumpType::Regions,
                _ => return None,
            };

            let compression = match &captures["extension"] {
                "gz" => CompressionAlgorithm::Gzip,
                "zst" => CompressionAlgorithm::Zstd,
                _ => return None,
            };

            Some(Dump {
                dump_type,
                date,
                compression,
            })
        });

        Ok(file_names)
    }

    pub fn list_dumps_by_config(
        &self,
        order: DumpOrder,
        kind: Option<DumpType>,
        start: Option<Date>,
        end: Option<Date>,
    ) -> Result<impl Iterator<Item = Dump>> {
        let mut res: Vec<Dump> = self.list_dumps()?.collect();

        match order {
            DumpOrder::Ascending => res.sort(),
            DumpOrder::Descending => res.sort_by(|a, b| b.cmp(a)),
        }

        let res = res.into_iter().filter(move |dump| {
            if let Some(ref kind) = kind {
                if &dump.dump_type != kind {
                    return false;
                }
            }

            if let Some(date) = start {
                if dump.date < date {
                    return false;
                }
            }

            if let Some(date) = end {
                if dump.date > date {
                    return false;
                }
            }

            true
        });

        Ok(res)
    }

    pub fn symlink_dumps<P: AsRef<Path>>(&self, dst: P) -> Result<()> {
        symlink::symlink_dir(self.get_directory(), dst)?;
        Ok(())
    }
}
