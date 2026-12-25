use anyhow::{anyhow, Result};
use clap::{Args, Parser, Subcommand};
use pallets::{Config, DumpOrder, DumpType, Manager};

/// Download and manage NationStates daily data dumps
#[derive(Parser)]
#[command(author, version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Download a daily data dump
    Download {
        /// A nation name or email address to identify you to NationStates
        #[clap(short, long)]
        user: Option<String>,

        /// The URL to download the dump from
        ///
        /// Supports {type} and {date} placeholders. {type} should be either regions or nations. {date} may take a strftime-style format such as {date:%Y/%m/%d}.
        #[clap(long)]
        url: Option<String>,

        #[clap(flatten)]
        dump: DumpArgs,

        /// Force download even if the dump already exists
        #[clap(long)]
        force: bool,
    },

    /// Delete a daily data dump
    Delete {
        #[clap(flatten)]
        dump: DumpArgs,
    },

    /// Get the path to a daily data dump
    Path {
        #[clap(flatten)]
        dump: DumpArgs,
    },

    /// List all downloaded daily data dumps
    List {
        /// Whether to list dumps in descending order
        #[clap(short, long, default_value_t = false)]
        descending: bool,

        /// The type of daily data dump to list
        #[clap(short, long)]
        kind: Option<DumpType>,

        /// The start date of daily data dumps to list
        #[clap(short, long)]
        start: Option<String>,

        /// The end date of daily data dumps to list
        #[clap(short, long)]
        end: Option<String>,
    },

    /// Get the path to the directory where daily data dumps are stored
    Prefix,

    /// Create a symbolic link to the folder containing all data dumps
    Link {
        /// The path to the symbolic link to create
        #[clap(default_value = ".")]
        path: String,
    },
}

#[derive(Args)]
#[group(multiple = true)]
struct DumpArgs {
    /// The type of daily data dump to get the path of
    #[clap(short = 't', long = "type")]
    dump_type: DumpType,

    /// The date of daily data dump to get the path of
    #[clap(short, long)]
    date: String,

    /// The format of the date of daily data dump to get the path of
    #[clap(short = 'f', long, default_value = "%Y-%m-%d")]
    date_format: String,
}

fn main() -> Result<()> {
    let args = Cli::parse();

    let manager = Manager::new()?;

    match args.command {
        Command::Download {
            user,
            url,
            dump,
            force,
        } => {
            let date = jiff::civil::Date::strptime(&dump.date_format, &dump.date)?;

            let config = Config::load()?;
            let user = user.or(config.user);

            // Resolve the URL first so that --user cannot be bypassed by
            // pointing --url (or download_url in the config file) at
            // nationstates.net.
            let url = match url.or(config.url) {
                Some(template) => Manager::expand_url_template(&template, &dump.dump_type, date)?,
                None => Manager::default_dump_url(&dump.dump_type, date),
            };

            if user.is_none() && is_nationstates_url(&url) {
                return Err(anyhow!(
                    "--user is required when downloading from nationstates.net"
                ));
            }

            let used_by = user
                .map(|user| format!(", usedBy:{user}"))
                .unwrap_or_default();
            let user_agent = format!(
                "{}/{} (by:Esfalsa{used_by})",
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION")
            );

            if !force && manager.has_dump(&dump.dump_type, date) {
                return Err(anyhow!("Dump already exists"));
            }

            manager.download_dump_from_url(&user_agent, &url, &dump.dump_type, date)?;
        }
        Command::Delete { dump } => {
            let date = jiff::civil::Date::strptime(&dump.date_format, &dump.date)?;

            if manager.has_dump(&dump.dump_type, date) {
                manager.delete_dump(&dump.dump_type, date)?;
            } else {
                return Err(anyhow!("Dump does not exist"));
            }
        }
        Command::Path { dump } => {
            let date = jiff::civil::Date::strptime(&dump.date_format, &dump.date)?;

            if manager.has_dump(&dump.dump_type, date) {
                println!("{}", manager.get_dump_path(&dump.dump_type, date).display());
            } else {
                return Err(anyhow!("Dump does not exist"));
            }
        }
        Command::List {
            descending,
            kind,
            start,
            end,
        } => {
            let order = if descending {
                DumpOrder::Descending
            } else {
                DumpOrder::Ascending
            };

            let start_date = start
                .map(|date| jiff::civil::Date::strptime("%Y-%m-%d", &date))
                .transpose()?;

            let end_date = end
                .map(|date| jiff::civil::Date::strptime("%Y-%m-%d", &date))
                .transpose()?;

            let dumps = manager.list_dumps_by_config(order, kind, start_date, end_date)?;

            for dump in dumps {
                println!("{} {}", dump.dump_type, dump.date);
            }
        }
        Command::Prefix => {
            println!("{}", manager.get_directory().display());
        }
        Command::Link { path } => {
            let path = std::path::Path::new(&path);

            if !path.exists() {
                manager.symlink_dumps(path)?;
            } else if path.is_dir() {
                let dumps = path.join("dumps");
                if dumps.exists() {
                    return Err(anyhow!("Path {} already exists", dumps.display()));
                } else {
                    manager.symlink_dumps(dumps)?;
                }
            } else {
                return Err(anyhow!("Path {} already exists", path.display()));
            }
        }
    }

    Ok(())
}

/// Whether `url` is hosted on nationstates.net or one of its subdomains
/// (e.g. `www.nationstates.net`), regardless of scheme, userinfo, or port.
fn is_nationstates_url(url: &str) -> bool {
    let Ok(uri) = url.parse::<http::Uri>() else {
        return false;
    };
    let Some(host) = uri.host() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    host == "nationstates.net" || host.ends_with(".nationstates.net")
}

#[cfg(test)]
mod tests {
    use super::is_nationstates_url;

    #[test]
    fn nationstates_hosts() {
        for url in [
            "https://nationstates.net/archive/regions",
            "https://www.nationstates.net/archive/regions",
            "https://user:pass@NATIONSTATES.NET:443/x",
            "http://sub.nationstates.net",
        ] {
            assert!(is_nationstates_url(url), "{url}");
        }
    }

    #[test]
    fn other_hosts() {
        for url in [
            "https://example.com/",
            "https://nationstates.net.evil.com/",
            "https://evil-nationstates.net/",
            "https://nationstates.net@evil.com/",
            "nationstates.net/archive", // no scheme: no host
            "not a url",
        ] {
            assert!(!is_nationstates_url(url), "{url}");
        }
    }
}
