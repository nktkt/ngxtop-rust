use crate::cli::{Cli, Command};
use crate::config_parser::{
    available_fields, build_pattern, detect_config_path, detect_log_config, extract_variables,
};
use crate::expr::{eval_pre_filter, eval_record_filter};
use crate::follow;
use crate::log_parser::{parse_line, Record};
use crate::processor::{Processor, ReportQuery};
use crate::{boxed_error, NgxResult};
use clap::Parser;
use signal_hook::consts::SIGHUP;
use std::fs::File;
use std::io::{self, BufRead, BufReader, IsTerminal, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub fn run() -> NgxResult<()> {
    let cli = Cli::parse();
    run_with_cli(cli)
}

pub fn run_with_cli(cli: Cli) -> NgxResult<()> {
    let verbose = cli.verbose > 0 || cli.debug;
    let (access_log, log_format) = resolve_log_source(&cli)?;

    if matches!(cli.command, Some(Command::Info)) {
        print_info(&access_log, &log_format)?;
        return Ok(());
    }

    if access_log != Path::new("stdin") && !access_log.exists() {
        return Err(boxed_error(format!(
            "access log file \"{}\" does not exist",
            access_log.display()
        )));
    }

    let pattern = build_pattern(&log_format)?;
    let spec = build_report_spec(&cli, &log_format);
    let mut processor = Processor::new(spec.queries, spec.fields)?;

    if access_log != Path::new("stdin") && !cli.no_follow {
        follow_file(
            &access_log,
            &pattern,
            &mut processor,
            &cli,
            verbose,
            Duration::from_secs_f64(cli.interval.max(0.1)),
        )
    } else {
        process_batch(&access_log, &pattern, &mut processor, &cli, verbose)?;
        println!("{}", processor.report()?);
        Ok(())
    }
}

struct ReportSpec {
    fields: Vec<String>,
    queries: Vec<ReportQuery>,
}

fn resolve_log_source(cli: &Cli) -> NgxResult<(PathBuf, String)> {
    if let Some(access_log) = &cli.access_log {
        return Ok((access_log.clone(), cli.log_format.clone()));
    }

    if !io::stdin().is_terminal() {
        return Ok((PathBuf::from("stdin"), cli.log_format.clone()));
    }

    detect_log_config(cli.config.as_deref())
}

fn print_info(access_log: &Path, log_format: &str) -> NgxResult<()> {
    println!(
        "nginx configuration file:\n  {}",
        detect_config_path()?.display()
    );
    println!("access log file:\n  {}", access_log.display());
    println!("access log format:\n  {log_format}");
    println!(
        "available variables:\n  {}",
        extract_variables(log_format).join(", ")
    );
    Ok(())
}

fn process_batch(
    access_log: &Path,
    pattern: &crate::config_parser::LogPattern,
    processor: &mut Processor,
    cli: &Cli,
    verbose: bool,
) -> NgxResult<()> {
    processor.start();
    let reader: Box<dyn BufRead> = if access_log == Path::new("stdin") {
        Box::new(BufReader::new(io::stdin()))
    } else {
        Box::new(BufReader::new(File::open(access_log)?))
    };

    for line in reader.lines() {
        let line = line?;
        if let Some(record) = parse_filtered_line(&line, pattern, cli, verbose)? {
            processor.insert_record(&record)?;
        }
    }

    Ok(())
}

fn follow_file(
    access_log: &Path,
    pattern: &crate::config_parser::LogPattern,
    processor: &mut Processor,
    cli: &Cli,
    verbose: bool,
    interval: Duration,
) -> NgxResult<()> {
    signal_hook::flag::register(SIGHUP, follow::rotation_flag())?;

    let opened = follow::open_file_with_retry(access_log, 5)?.ok_or_else(|| {
        boxed_error(format!(
            "failed to open {} after retries",
            access_log.display()
        ))
    })?;
    let mut current_inode = opened.inode;
    let mut current_size = opened.size;
    let mut reader = BufReader::new(opened.file);
    reader.seek(SeekFrom::End(0))?;

    processor.start();
    let mut last_report = Instant::now();

    loop {
        if follow::should_reopen_file(access_log, current_inode, current_size)
            || follow::check_rotation_signal()
        {
            let opened = follow::open_file_with_retry(access_log, 5)?.ok_or_else(|| {
                boxed_error(format!(
                    "failed to reopen {} after retries",
                    access_log.display()
                ))
            })?;
            current_inode = opened.inode;
            current_size = opened.size;
            reader = BufReader::new(opened.file);
            reader.seek(SeekFrom::End(0))?;
            follow::clear_rotation_signal();
        }

        let mut line = String::new();
        let bytes = reader.read_line(&mut line)?;
        if bytes == 0 {
            if last_report.elapsed() >= interval {
                print_live_report(processor)?;
                last_report = Instant::now();
            }
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }

        current_size = reader.stream_position()?;
        if let Some(record) = parse_filtered_line(&line, pattern, cli, verbose)? {
            processor.insert_record(&record)?;
        }

        if last_report.elapsed() >= interval {
            print_live_report(processor)?;
            last_report = Instant::now();
        }
    }
}

fn parse_filtered_line(
    line: &str,
    pattern: &crate::config_parser::LogPattern,
    cli: &Cli,
    verbose: bool,
) -> NgxResult<Option<Record>> {
    if cli.debug {
        eprintln!("line:\n{}", line.trim_end());
    }

    if let Some(expr) = &cli.pre_filter {
        if !eval_pre_filter(expr, line)? {
            return Ok(None);
        }
    }

    let Some(record) = parse_line(line, pattern, verbose) else {
        return Ok(None);
    };

    if let Some(expr) = &cli.filter {
        if !eval_record_filter(expr, &record)? {
            return Ok(None);
        }
    }

    if cli.debug {
        eprintln!("parsed record:\n{record:#?}");
    }

    Ok(Some(record))
}

fn print_live_report(processor: &Processor) -> NgxResult<()> {
    print!("\x1b[2J\x1b[H{}", processor.report()?);
    Ok(())
}

fn build_report_spec(cli: &Cli, log_format: &str) -> ReportSpec {
    let available = available_fields(log_format);
    let mut fields = Vec::new();
    let mut queries = Vec::new();

    match &cli.command {
        Some(Command::Print { vars }) => {
            fields.extend(vars.iter().cloned());
            let selections = vars.join(", ");
            queries.push(ReportQuery {
                label: format!("{}:", vars.join(", ")),
                sql: format!("SELECT {selections} FROM log GROUP BY {selections}"),
            });
        }
        Some(Command::Top { vars }) => {
            for var in vars {
                fields.push(var.clone());
                queries.push(ReportQuery {
                    label: format!("top {var}"),
                    sql: format!(
                        "SELECT {var}, count(1) AS count FROM log GROUP BY {var} ORDER BY count DESC LIMIT {}",
                        cli.limit
                    ),
                });
            }
        }
        Some(Command::Avg { vars }) => {
            fields.extend(vars.iter().cloned());
            let selections = vars
                .iter()
                .map(|var| format!("avg({var})"))
                .collect::<Vec<_>>()
                .join(", ");
            queries.push(ReportQuery {
                label: format!("average {:?}", vars),
                sql: format!("SELECT {selections} FROM log"),
            });
        }
        Some(Command::Sum { vars }) => {
            fields.extend(vars.iter().cloned());
            let selections = vars
                .iter()
                .map(|var| format!("sum({var})"))
                .collect::<Vec<_>>()
                .join(", ");
            queries.push(ReportQuery {
                label: format!("sum {:?}", vars),
                sql: format!("SELECT {selections} FROM log"),
            });
        }
        Some(Command::Query { query }) => {
            fields.extend(available.iter().cloned());
            queries.push(ReportQuery {
                label: "query".to_string(),
                sql: query.join(" "),
            });
        }
        Some(Command::Info) => {}
        None => {
            fields.push("status_type".to_string());
            fields.push("bytes_sent".to_string());
            fields.push(cli.group_by.clone());
            add_expr_refs(&mut fields, &cli.order_by, &available);
            add_expr_refs(&mut fields, &cli.having, &available);
            for aggregation in &cli.aggregations {
                add_expr_refs(&mut fields, aggregation, &available);
            }

            let extra = if cli.aggregations.is_empty() {
                String::new()
            } else {
                format!(",\n       {}", cli.aggregations.join(",\n       "))
            };

            queries.push(ReportQuery {
                label: "Summary:".to_string(),
                sql: format!(
                    "SELECT
       count(1) AS count,
       avg(bytes_sent) AS avg_bytes_sent{extra},
       count(CASE WHEN status_type = 2 THEN 1 END) AS '2xx',
       count(CASE WHEN status_type = 3 THEN 1 END) AS '3xx',
       count(CASE WHEN status_type = 4 THEN 1 END) AS '4xx',
       count(CASE WHEN status_type = 5 THEN 1 END) AS '5xx'
     FROM log
     ORDER BY {} DESC
     LIMIT {}",
                    cli.order_by, cli.limit
                ),
            });
            queries.push(ReportQuery {
                label: "Detailed:".to_string(),
                sql: format!(
                    "SELECT
       {},
       count(1) AS count,
       avg(bytes_sent) AS avg_bytes_sent{extra},
       count(CASE WHEN status_type = 2 THEN 1 END) AS '2xx',
       count(CASE WHEN status_type = 3 THEN 1 END) AS '3xx',
       count(CASE WHEN status_type = 4 THEN 1 END) AS '4xx',
       count(CASE WHEN status_type = 5 THEN 1 END) AS '5xx'
     FROM log
     GROUP BY {}
     HAVING {}
     ORDER BY {} DESC
     LIMIT {}",
                    cli.group_by, cli.group_by, cli.having, cli.order_by, cli.limit
                ),
            });
        }
    }

    if fields.is_empty() {
        fields.push("status".to_string());
    }

    ReportSpec {
        fields: dedup(fields),
        queries,
    }
}

fn add_expr_refs(fields: &mut Vec<String>, expr: &str, available: &[String]) {
    for token in expr.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_')) {
        if token.is_empty() {
            continue;
        }
        if available.iter().any(|field| field == token)
            && !fields.iter().any(|field| field == token)
        {
            fields.push(token.to_string());
        }
    }
}

fn dedup(fields: Vec<String>) -> Vec<String> {
    let mut unique = Vec::new();
    for field in fields {
        if !unique.contains(&field) {
            unique.push(field);
        }
    }
    unique
}
