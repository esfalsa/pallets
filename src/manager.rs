use crate::{symlink, Dump, DumpOrder, DumpType, DumpUrl};

use anyhow::{anyhow, Context, Result};
use directories::ProjectDirs;
use jiff::civil::Date;
use regex::Regex;
use std::{
    fs::File,
    io::{Read, Seek, Write},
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

    pub fn get_dump_path(&self, dump_type: &DumpType, date: Date) -> PathBuf {
        self.directory
            .join(format!("{}-{}-xml.gz", date, dump_type))
    }

    pub fn download_dump_from_url(
        &self,
        user_agent: &str,
        url: DumpUrl,
        dump: &DumpType,
        date: Date,
    ) -> Result<()> {
        let response = ureq::get(url.as_str())
            .header("User-Agent", user_agent)
            .call()
            .with_context(|| format!("Failed to download dump from {url}"))?;

        let mut reader = response.into_body().into_reader();
        let mut magic = [0u8; 3];
        reader
            .read_exact(&mut magic)
            .context("Failed to read response body")?;

        // https://www.rfc-editor.org/info/rfc1952/
        // 1f, 8b: gzip magic number
        // 08: deflate compression
        if magic != [0x1F, 0x8B, 0x08] {
            return Err(anyhow!(
                "Downloaded file is not a Deflate-compressed gzip archive (magic number: {:02X} {:02X}; compression: {:02X})",
                magic[0],
                magic[1],
                magic[2]
            ));
        }

        let mut file = File::create(self.get_dump_path(dump, date))?;
        file.write_all(&magic)?;
        std::io::copy(&mut reader, &mut file)?;
        Ok(())
    }

    pub fn recompress_dump(
        &self,
        dump_type: &DumpType,
        date: Date,
        level: flate2::Compression,
    ) -> Result<()> {
        let dump_path = self.get_dump_path(dump_type, date);

        let dump = File::open(&dump_path)
            .with_context(|| format!("dump {} does not exist", dump_path.display()))?;
        let mut dump_reader = flate2::read::GzDecoder::new(dump);
        let mut tmpfile = tempfile::tempfile()?;
        std::io::copy(&mut dump_reader, &mut tmpfile)?;
        tmpfile.rewind()?;

        let dump = File::create(&dump_path)?;
        let mut dump_writer = flate2::write::GzEncoder::new(dump, level);
        std::io::copy(&mut tmpfile, &mut dump_writer)?;
        dump_writer.finish()?;

        Ok(())
    }

    pub fn delete_dump(&self, dump_type: &DumpType, date: Date) -> Result<()> {
        let dump_path = self.get_dump_path(dump_type, date);
        std::fs::remove_file(dump_path)?;
        Ok(())
    }

    pub fn has_dump(&self, dump_type: &DumpType, date: Date) -> bool {
        self.get_dump_path(dump_type, date).exists()
    }

    pub fn list_dumps(&self) -> Result<impl Iterator<Item = Dump>> {
        let regex = Regex::new(r"^(?<date>\d{4}-\d{2}-\d{2})-(?<type>nations|regions)-xml\.gz$")?;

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
