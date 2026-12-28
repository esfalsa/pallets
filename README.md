# pallets

> Command-line download manager for NationStates daily data dumps

## Install

```sh
cargo install --git https://github.com/esfalsa/pallets
```

## Usage

Some of the more common use cases are shown below. See `pallets --help` for more detailed information.

### Download a daily data dump

Download a dump from NationStates:

```sh
pallets download --user Esfalsa --type regions --date 2022-04-01
```

Download a dump from a third-party archive by specifying `--url`:

```sh
pallets download --url 'https://example.com/dumps/{date}-{type}-xml.gz' --type regions --date 2022-04-01
```

The URL supports placeholders for:

- `{type}`: the type of dump, `regions` or `nations`
- `{date}`: the ISO 8601 date, optionally with strftime-style format specifiers as [supported](https://docs.rs/jiff/latest/jiff/fmt/strtime/index.html#conversion-specifications) by Jiff, such as `{date:%Y%m%d}`.

Re-compress the downloaded dump with gzip or zstd:

```sh
pallets download --user Esfalsa --type regions --date 2022-04-01 --compression zstd
pallets download --user Esfalsa --type regions --date 2022-04-01 --compression gzip --level 9
```

### Delete a daily data dump

```sh
pallets delete --type regions --date 2022-04-01
```

### List downloaded daily data dumps

```sh
pallets list
```

### Manage configuration

Set default values for `user`, `url`, or `compression`:

```sh
pallets config set user Esfalsa
pallets config set url 'https://example.com/dumps/{date}-{type}-xml.gz'
pallets config set compression zstd
```

The configured compression algorithm is used when downloading unless `--compression` is supplied. Use `gzip` or `zstd` as the value; set it to an empty value to unset it.

Read or manage configuration values:

```sh
pallets config get user
pallets config list
pallets config path
```

Unset a configuration value:

```sh
pallets config set url ''
```

## Contributing

Contributions, bug reports, and feature requests are welcome! Feel free to create an [issue](https://github.com/esfalsa/pallets/issues) or [pull request](https://github.com/esfalsa/pallets/pulls).

## License

[AGPLv3](./LICENSE)
