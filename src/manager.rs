use crate::{symlink, CompressionAlgorithm, Dump, DumpOrder, DumpType, DumpUrl};

use anyhow::{anyhow, Context, Result};
use directories::ProjectDirs;
use jiff::civil::Date;
use regex::Regex;
use std::{
    fs::File,
    io::{Cursor, Read, Write},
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
        compression: CompressionAlgorithm,
    ) -> PathBuf {
        self.directory.join(format!(
            "{}-{}-xml.{}",
            date,
            dump_type,
            compression.extension()
        ))
    }

    pub fn get_existing_dump_path(&self, dump_type: &DumpType, date: Date) -> Option<PathBuf> {
        CompressionAlgorithm::ALL
            .iter()
            .copied()
            .find_map(|compression| {
                let path = self.get_dump_path(dump_type, date, compression);
                path.exists().then_some(path)
            })
    }

    pub fn download_dump_from_url(
        &self,
        user_agent: &str,
        url: DumpUrl,
        dump: &DumpType,
        date: Date,
        target_compression: Option<CompressionAlgorithm>,
        target_level: Option<i32>,
    ) -> Result<()> {
        if let (Some(compression), Some(level)) = (target_compression, target_level) {
            if !compression.is_valid_level(level) {
                return Err(anyhow!(
                    "Invalid compression level {level} for {compression}"
                ));
            }
        }

        let response = ureq::get(url.as_str())
            .header("User-Agent", user_agent)
            .call()
            .with_context(|| format!("Failed to download dump from {url}"))?;

        let mut reader = response.into_body().into_reader();
        let mut magic = [0u8; 4];
        reader
            .read_exact(&mut magic)
            .context("Failed to read response body")?;

        let source_compression = match magic {
            // https://www.rfc-editor.org/info/rfc1952/
            // 1f 8b: gzip magic number
            // 08: deflate compression
            [0x1F, 0x8B, 0x08, _] => CompressionAlgorithm::Gzip,
            // https://www.rfc-editor.org/info/rfc8878/
            // 28 b5 2f fd: zstd magic number (0xFD2FB528 little-endian)
            [0x28, 0xB5, 0x2F, 0xFD] => CompressionAlgorithm::Zstd,
            _ => {
                return Err(anyhow!(
                    "Downloaded file is not a gzip or zstd archive (magic: {:02x?})",
                    magic
                ))
            }
        };

        let output_compression = target_compression.unwrap_or(source_compression);
        if target_compression.is_none() {
            if let Some(level) = target_level {
                if !output_compression.is_valid_level(level) {
                    return Err(anyhow!(
                        "Invalid compression level {level} for {output_compression}"
                    ));
                }
            }
        }

        let out_path = self.get_dump_path(dump, date, output_compression);
        let mut out_file = File::create(&out_path)
            .with_context(|| format!("Failed to create output file {}", out_path.display()))?;

        if target_level.is_some() || target_compression.is_some_and(|c| c != source_compression) {
            let full_stream = Cursor::new(magic).chain(reader);
            crate::compression::recompress_dump(
                full_stream,
                &mut out_file,
                source_compression,
                output_compression,
                target_level,
            )?;
        } else {
            out_file.write_all(&magic)?;
            std::io::copy(&mut reader, &mut out_file)?;
        }

        Ok(())
    }

    pub fn delete_dump(&self, dump_type: &DumpType, date: Date) -> Result<()> {
        for compression in CompressionAlgorithm::ALL.iter() {
            let dump_path = self.get_dump_path(dump_type, date, *compression);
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
        let regex =
            Regex::new(r"^(?<date>\d{4}-\d{2}-\d{2})-(?<type>nations|regions)-xml\.(?:gz|zst)$")?;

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

            Some(Dump { dump_type, date })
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
