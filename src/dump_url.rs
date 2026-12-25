use crate::DumpType;
use anyhow::{anyhow, Context, Result};
use jiff::civil::Date;
use regex::Regex;
use std::fmt::Display;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DumpUrl(String);

impl DumpUrl {
    /// The default NationStates archive URL for a dump.
    pub fn nationstates(dump_type: &DumpType, date: Date) -> Self {
        Self(format!(
            "https://www.nationstates.net/archive/{dump_type}/{date}-{dump_type}-xml.gz"
        ))
    }

    pub fn from_template(template: &str, dump_type: &DumpType, date: Date) -> Result<Self> {
        let re = Regex::new(r"\{type\}|\{date\}|\{date:([^}]*)\}")?;
        let mut out = String::with_capacity(template.len());
        let mut last = 0;

        for caps in re.captures_iter(template) {
            let whole = caps.get(0).unwrap();
            out.push_str(&template[last..whole.start()]);

            let replacement = match caps.get(1) {
                None if whole.as_str() == "{type}" => dump_type.to_string(),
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
        Self::validate(&out)?;
        Ok(Self(out))
    }

    fn validate(url: &str) -> Result<()> {
        let uri = url
            .parse::<http::Uri>()
            .with_context(|| format!("Invalid URL {url:?}"))?;
        if uri.scheme_str().is_none() {
            return Err(anyhow!("Invalid URL {url:?}: missing scheme"));
        }
        if uri.host().is_none() {
            return Err(anyhow!("Invalid URL {url:?}: missing host"));
        }
        Ok(())
    }

    pub fn resolve(template: Option<&str>, dump_type: &DumpType, date: Date) -> Result<Self> {
        match template {
            Some(template) => Self::from_template(template, dump_type, date),
            None => Ok(Self::nationstates(dump_type, date)),
        }
    }

    pub fn is_nationstates(&self) -> bool {
        let Ok(uri) = self.0.parse::<http::Uri>() else {
            return false;
        };
        let Some(host) = uri.host() else {
            return false;
        };
        let host = host.to_ascii_lowercase();
        host == "nationstates.net" || host.ends_with(".nationstates.net")
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for DumpUrl {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Display for DumpUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
