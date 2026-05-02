# ngxtop

`ngxtop` is a Rust command-line tool for real-time access log metrics. It
parses nginx, Apache-style, and Caddy JSON access logs and prints compact
`top`-like summaries for troubleshooting live traffic.

This repository is a Rust rewrite of the original Python `ngxtop` interface.

## Features

- Parse nginx `combined` and `common` access logs.
- Parse custom nginx `log_format` strings.
- Parse Caddy JSON access logs with host and request path support.
- Process existing logs with `--no-follow`.
- Follow live logs by default, including inode/truncation rotation detection.
- Reopen followed logs on `SIGHUP`.
- Group, filter, sort, and aggregate records through a SQLite-backed processor.
- Run `print`, `top`, `avg`, `sum`, and raw `query` commands.
- Use Python-style filter expressions such as `status >= 400` and
  `request_path.startswith("/api")`.

## Build

```sh
cargo build --release
```

The binary is created at:

```sh
target/release/ngxtop
```

## Usage

```text
Usage:
    ngxtop [options]
    ngxtop [options] (print|top|avg|sum) <var> ...
    ngxtop info
    ngxtop query <sql>
```

Common options:

```text
-l, --access-log <file>      Access log file to parse
-f, --log-format <format>    combined, common, caddy, or a custom nginx log_format
    --no-follow              Process current file contents and exit
-t, --interval <seconds>     Report interval in follow mode
-g, --group-by <var>         Group variable for the default report
-w, --having <expr>          SQL HAVING clause
-o, --order-by <expr>        SQL ORDER BY expression
-n, --limit <number>         Number of rows in top/detail output
-a, --a <expr>               Add an aggregate expression to default output
-c, --config <file>          Parse nginx config for log path and format
-i, --filter <expr>          Filter parsed records
-p, --pre-filter <expr>      Filter raw lines before parsing
-v, --verbose                Verbose diagnostics
-d, --debug                  Print each line and parsed record
```

## Examples

Read an existing nginx access log and exit:

```sh
ngxtop --no-follow -l /var/log/nginx/access.log
```

Show the top client IP addresses:

```sh
ngxtop --no-follow -l /var/log/nginx/access.log top remote_addr
```

Print 4xx and 5xx responses with their referrers:

```sh
ngxtop --no-follow -l /var/log/nginx/access.log \
  --filter 'status >= 400' print request status http_referer
```

Parse Caddy JSON access logs:

```sh
ngxtop --no-follow -l /var/log/caddy/access.log -f caddy
```

Group Caddy traffic by host:

```sh
ngxtop --no-follow -l /var/log/caddy/access.log -f caddy --group-by host
```

Run a raw SQL report against parsed records:

```sh
ngxtop --no-follow -l /var/log/caddy/access.log -f caddy \
  query 'SELECT status, count(1) AS count FROM log GROUP BY status'
```

## Filter Expressions

`--filter` and `--pre-filter` support Python-style expressions, including:

- comparison operators: `==`, `!=`, `>`, `>=`, `<`, `<=`
- boolean operators: `and`, `or`, `not`
- membership: `in`, `not in`
- arithmetic: `+`, `-`, `*`, `/`, `//`, `%`
- functions: `len(...)`, `int(...)`, `float(...)`, `str(...)`, `bool(...)`
- string methods: `startswith`, `endswith`, `contains`, `find`, `lower`,
  `upper`, `strip`, `lstrip`, `rstrip`

Examples:

```sh
ngxtop --no-follow -l access.log --filter 'status >= 400'
ngxtop --no-follow -l access.log --filter 'request_path.startswith("/api")'
ngxtop --no-follow -l access.log --filter 'bytes_sent / 1024 > 100'
```

## Supported Fields

The built-in `combined` and `common` formats expose nginx variables from the
log format plus derived fields:

- `status_type`
- `bytes_sent`
- `request_path`

The `caddy` format exposes:

- `remote_addr`
- `remote_user`
- `time_local`
- `request`
- `status`
- `body_bytes_sent`
- `bytes_sent`
- `http_referer`
- `http_user_agent`
- `request_time`
- `request_uri`
- `request_path`
- `host`

## Development

```sh
cargo fmt
cargo test --offline
cargo clippy --offline -- -D warnings
cargo build --release --offline
```

## License

MIT
