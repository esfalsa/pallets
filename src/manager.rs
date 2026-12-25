use crate::{symlink, Dump, DumpOrder, DumpType};

use anyhow::{anyhow, Context, Result};
use directories::ProjectDirs;
use jiff::civil::Date;
use regex::Regex;
use std::{
    fs::File,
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

    pub fn default_dump_url(dump: &DumpType, date: Date) -> String {
        // `Date`'s `Display` is ISO 8601 (`%Y-%m-%d`).
        format!("https://www.nationstates.net/archive/{dump}/{date}-{dump}-xml.gz")
    }

    /// Expand only `{type}` and `{date}` / `{date:<format>}` in a URL
    /// template. Any other `{...}` sequence is left untouched, so custom
    /// URLs containing brace-like text are not affected.
    pub fn expand_url_template(template: &str, dump: &DumpType, date: Date) -> Result<String> {
        let re = Regex::new(r"\{type\}|\{date\}|\{date:([^}]*)\}")?;
        let mut out = String::with_capacity(template.len());
        let mut last = 0;

        for caps in re.captures_iter(template) {
            let whole = caps.get(0).unwrap();
            out.push_str(&template[last..whole.start()]);

            let replacement = match caps.get(1) {
                None if whole.as_str() == "{type}" => dump.to_string(),
                None => date.to_string(), // `{date}`, i.e. `%F`
                Some(format) if format.as_str().is_empty() => {
                    return Err(anyhow!(
                        "{{date:}} requires a format in URL template: {template}"
                    ));
                }
                Some(format) => {
                    jiff::fmt::strtime::format(format.as_str(), date).with_context(|| {
                        format!("Invalid date format in URL template: {}", format.as_str())
                    })?
                }
            };

            out.push_str(&replacement);
            last = whole.end();
        }

        out.push_str(&template[last..]);
        Ok(out)
    }

    pub fn download_dump(&self, user_agent: &str, dump: &DumpType, date: Date) -> Result<()> {
        self.download_dump_from_url(user_agent, &Self::default_dump_url(dump, date), dump, date)
    }

    pub fn download_dump_from_url(
        &self,
        user_agent: &str,
        url: &str,
        dump: &DumpType,
        date: Date,
    ) -> Result<()> {
        let response = ureq::get(url).header("User-Agent", user_agent).call()?;

        match response.headers().get("Content-Type").map(|v| v.as_bytes()) {
            Some(b"application/x-gzip") => {
                let mut file = File::create(self.get_dump_path(dump, date))?;
                std::io::copy(&mut response.into_body().into_reader(), &mut file)?;
                Ok(())
            }
            Some(content_type) => Err(anyhow!(
                "Unexpected content type: {}",
                String::from_utf8_lossy(content_type)
            )),
            None => Err(anyhow!("Could not determine content type")),
        }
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
    use super::*;

    fn date() -> Date {
        Date::strptime("%Y-%m-%d", "2022-04-01").unwrap()
    }

    #[test]
    fn default_url() {
        assert_eq!(
            Manager::default_dump_url(&DumpType::Regions, date()),
            "https://www.nationstates.net/archive/regions/2022-04-01-regions-xml.gz"
        );
    }

    #[test]
    fn expands_placeholders() {
        let expanded = Manager::expand_url_template(
            "https://example.com/{date:%Y%m%d}-{type}-xml.gz",
            &DumpType::Nations,
            date(),
        )
        .unwrap();
        assert_eq!(expanded, "https://example.com/20220401-nations-xml.gz");

        let expanded = Manager::expand_url_template(
            "https://example.com/{date}/{type}",
            &DumpType::Regions,
            date(),
        )
        .unwrap();
        assert_eq!(expanded, "https://example.com/2022-04-01/regions");
    }

    #[test]
    fn leaves_other_braces_untouched() {
        let expanded = Manager::expand_url_template(
            "https://example.com/{other}/{type}",
            &DumpType::Regions,
            date(),
        )
        .unwrap();
        assert_eq!(expanded, "https://example.com/{other}/regions");
    }

    #[test]
    fn rejects_empty_and_invalid_date_formats() {
        assert!(Manager::expand_url_template("{date:}", &DumpType::Regions, date()).is_err());
        assert!(Manager::expand_url_template("{date:%Q}", &DumpType::Regions, date()).is_err());
    }
}
