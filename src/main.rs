use anyhow::{anyhow, Result};
use clap::{Args, Parser, Subcommand};
use pallets::{
    transcode_stream, Client, CompressionAlgorithm, Config, DumpOrder, DumpType, DumpUrl, Manager,
};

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

        /// Re-compress the downloaded dump using this algorithm
        ///
        /// Overrides the configured compression algorithm.
        #[clap(long, value_enum)]
        compression: Option<CompressionAlgorithm>,

        /// Change the compression level of the dump
        ///
        /// For gzip, use a level from 1 to 9. For zstd, use its supported level range
        /// (0 selects the default).
        #[clap(long, allow_negative_numbers = true)]
        level: Option<i32>,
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

    /// Display or change configuration settings for pallets
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
}

#[derive(Subcommand)]
enum ConfigCommand {
    /// Print the value of a configuration key
    Get {
        /// The configuration key to get
        key: String,
    },

    /// Set the value of a configuration key
    Set {
        /// The configuration key to set
        key: String,
        /// The value to set
        value: String,
    },

    /// List all configured settings
    List,

    /// Print the path to the configuration file
    Path,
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

    match args.command {
        Command::Download {
            user,
            url,
            dump,
            force,
            compression,
            level,
        } => {
            let manager = Manager::new()?;
            let date = jiff::civil::Date::strptime(&dump.date_format, &dump.date)?;

            let config = Config::load()?;
            let user = user.or(config.user);
            let compression = compression.or(config.compression);

            let url = DumpUrl::resolve(url.or(config.url).as_deref(), &dump.dump_type, date)?;

            if user.is_none() && url.is_nationstates() {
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

            let downloaded = Client::new(user_agent).fetch(url)?;
            let source_compression = downloaded.compression();
            let output_compression = compression.unwrap_or(source_compression);

            let transcoded =
                transcode_stream(downloaded, source_compression, output_compression, level)?;
            manager.write_dump(&dump.dump_type, date, output_compression, transcoded)?;
        }
        Command::Delete { dump } => {
            let manager = Manager::new()?;
            let date = jiff::civil::Date::strptime(&dump.date_format, &dump.date)?;

            if manager.has_dump(&dump.dump_type, date) {
                manager.delete_dump(&dump.dump_type, date)?;
            } else {
                return Err(anyhow!("Dump does not exist"));
            }
        }
        Command::Path { dump } => {
            let manager = Manager::new()?;
            let date = jiff::civil::Date::strptime(&dump.date_format, &dump.date)?;

            if let Some(path) = manager.get_existing_dump_path(&dump.dump_type, date) {
                println!("{}", path.display());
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
            let manager = Manager::new()?;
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
                println!("{} {} {}", dump.dump_type, dump.date, dump.compression);
            }
        }
        Command::Prefix => {
            let manager = Manager::new()?;
            println!("{}", manager.get_directory().display());
        }
        Command::Link { path } => {
            let manager = Manager::new()?;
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
        Command::Config { command } => match command {
            ConfigCommand::Get { key } => {
                let config = Config::load()?;
                let value = config
                    .get(&key)?
                    .ok_or_else(|| anyhow!("Config key {key:?} is not set"))?;
                println!("{value}");
            }
            ConfigCommand::Set { key, value } => {
                let mut config = Config::load()?;
                config.set(&key, value)?;
                config.save()?;
            }
            ConfigCommand::List => {
                let config = Config::load()?;
                for key in Config::KEYS {
                    if let Some(value) = config.get(key)? {
                        println!("{key} = {value}");
                    }
                }
            }
            ConfigCommand::Path => {
                let path = Config::path()
                    .ok_or_else(|| anyhow!("Could not find valid config directory"))?;
                println!("{}", path.display());
            }
        },
    }

    Ok(())
}
