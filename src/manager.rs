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
        let header = dump_reader
            .header()
            .cloned()
            .context("Failed to read gzip header")?;
        let mut tmpfile = tempfile::tempfile()?;
        std::io::copy(&mut dump_reader, &mut tmpfile)?;
        tmpfile.rewind()?;

        let dump = File::create(&dump_path)?;
        let mut builder = flate2::GzBuilder::new()
            .mtime(header.mtime())
            .operating_system(header.operating_system());
        if let Some(extra) = header.extra() {
            builder = builder.extra(extra);
        }
        if let Some(filename) = header.filename() {
            builder = builder.filename(filename);
        }
        if let Some(comment) = header.comment() {
            builder = builder.comment(comment);
        }
        let mut dump_writer = builder.write(dump, level);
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

#[cfg(test)]
mod tests {
    use super::Manager;
    use crate::DumpType;
    use jiff::civil::Date;
    use std::io::{Read, Write};

    #[test]
    fn recompress_preserves_gzip_header_metadata() {
        let directory = tempfile::tempdir().unwrap();
        let manager = Manager {
            directory: directory.path().to_path_buf(),
        };
        let dump_type = DumpType::Nations;
        let date = Date::strptime("%Y-%m-%d", "2021-12-05").unwrap();
        let dump_path = manager.get_dump_path(&dump_type, date);
        let payload = b"nations data";

        let mut source = flate2::GzBuilder::new()
            .extra([1, 2, 3, 4])
            .filename(b"nations.xml".to_vec())
            .comment(b"original dump".to_vec())
            .operating_system(3)
            .mtime(1_638_675_351)
            .write(Vec::new(), flate2::Compression::default());
        source.write_all(payload).unwrap();
        std::fs::write(&dump_path, source.finish().unwrap()).unwrap();

        manager
            .recompress_dump(&dump_type, date, flate2::Compression::new(9))
            .unwrap();

        let compressed = std::fs::read(&dump_path).unwrap();
        let mut decoder = flate2::read::GzDecoder::new(compressed.as_slice());
        let header = decoder.header().unwrap();
        assert_eq!(header.filename(), Some(&b"nations.xml"[..]));
        assert_eq!(header.comment(), Some(&b"original dump"[..]));
        assert_eq!(header.extra(), Some(&[1, 2, 3, 4][..]));
        assert_eq!(header.operating_system(), 3);
        assert_eq!(header.mtime(), 1_638_675_351);

        let mut decompressed = Vec::new();
        decoder.read_to_end(&mut decompressed).unwrap();
        assert_eq!(decompressed, payload.to_vec());
    }
}
