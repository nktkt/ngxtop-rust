use crate::{boxed_error, NgxResult};
use regex::Regex;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const LOG_FORMAT_COMBINED: &str = "$remote_addr - $remote_user [$time_local] \
\"$request\" $status $body_bytes_sent \"$http_referer\" \"$http_user_agent\"";
pub const LOG_FORMAT_COMMON: &str = "$remote_addr - $remote_user [$time_local] \
\"$request\" $status $body_bytes_sent \"$http_x_forwarded_for\"";

#[derive(Clone, Debug)]
pub enum LogPattern {
    Caddy,
    Regex(Regex),
}

pub fn detect_config_path() -> NgxResult<PathBuf> {
    let output = Command::new("nginx")
        .arg("-V")
        .output()
        .map_err(|_| {
            boxed_error(
                "Access log file or format was not set and nginx config file cannot be detected. Perhaps nginx is not in your PATH?",
            )
        })?;

    let version_output = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let conf_path = Regex::new(r"--conf-path=(\S*)")?;
    if let Some(capture) = conf_path.captures(&version_output) {
        return Ok(PathBuf::from(capture.get(1).unwrap().as_str()));
    }

    let prefix = Regex::new(r"--prefix=(\S*)")?;
    if let Some(capture) = prefix.captures(&version_output) {
        return Ok(PathBuf::from(capture.get(1).unwrap().as_str()).join("conf/nginx.conf"));
    }

    Ok(PathBuf::from("/etc/nginx/nginx.conf"))
}

pub fn detect_log_config(config_path: Option<&Path>) -> NgxResult<(PathBuf, String)> {
    let config_path = match config_path {
        Some(path) => path.to_path_buf(),
        None => detect_config_path()?,
    };

    if !config_path.exists() {
        return Err(boxed_error(format!(
            "Nginx config file not found: {}",
            config_path.display()
        )));
    }

    let config = fs::read_to_string(&config_path)?;
    let access_logs = get_access_logs(&config);
    if access_logs.is_empty() {
        return Err(boxed_error(format!(
            "Access log file is not provided and ngxtop cannot detect it from your config file ({}).",
            config_path.display()
        )));
    }

    let log_formats: BTreeMap<_, _> = get_log_formats(&config).into_iter().collect();
    let (log_path, format_name) = if access_logs.len() == 1 {
        access_logs[0].clone()
    } else {
        choose_access_log(&access_logs)?
    };

    let log_format = if format_name == "combined" {
        LOG_FORMAT_COMBINED.to_string()
    } else {
        log_formats.get(&format_name).cloned().ok_or_else(|| {
            boxed_error(format!(
                "Incorrect format name set in config for access log file \"{}\"",
                log_path
            ))
        })?
    };

    Ok((PathBuf::from(log_path), log_format))
}

pub fn get_access_logs(config: &str) -> Vec<(String, String)> {
    directives(config)
        .into_iter()
        .filter_map(|directive| {
            if directive.first().map(String::as_str) != Some("access_log") || directive.len() < 2 {
                return None;
            }

            let path = directive[1].clone();
            if path == "off" || path.starts_with("syslog:") {
                return None;
            }

            let format_name = directive
                .get(2)
                .filter(|value| !value.contains('='))
                .cloned()
                .unwrap_or_else(|| "combined".to_string());
            Some((path, format_name))
        })
        .collect()
}

pub fn get_log_formats(config: &str) -> Vec<(String, String)> {
    directives(config)
        .into_iter()
        .filter_map(|directive| {
            if directive.first().map(String::as_str) != Some("log_format") || directive.len() < 3 {
                return None;
            }
            Some((directive[1].clone(), directive[2..].join("")))
        })
        .collect()
}

pub fn build_pattern(log_format: &str) -> NgxResult<LogPattern> {
    let log_format = normalize_log_format(log_format);
    if log_format == "caddy" {
        return Ok(LogPattern::Caddy);
    }

    let variable = Regex::new(r"\$([a-zA-Z0-9_]+)")?;
    let mut pattern = String::from("^");
    let mut last = 0;
    for capture in variable.captures_iter(&log_format) {
        let matched = capture.get(0).unwrap();
        pattern.push_str(&regex::escape(&log_format[last..matched.start()]));
        pattern.push_str("(?P<");
        pattern.push_str(capture.get(1).unwrap().as_str());
        pattern.push_str(">.*)");
        last = matched.end();
    }
    pattern.push_str(&regex::escape(&log_format[last..]));
    pattern.push('$');

    Ok(LogPattern::Regex(Regex::new(&pattern)?))
}

pub fn extract_variables(log_format: &str) -> Vec<String> {
    let normalized = normalize_log_format(log_format);
    if normalized == "caddy" {
        return [
            "remote_addr",
            "remote_user",
            "time_local",
            "request",
            "status",
            "body_bytes_sent",
            "http_referer",
            "http_user_agent",
            "request_time",
            "request_uri",
            "request_path",
            "host",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
    }

    let variable = Regex::new(r"\$([a-zA-Z0-9_]+)").expect("valid variable regex");
    let mut variables = Vec::new();
    for capture in variable.captures_iter(&normalized) {
        let name = capture.get(1).unwrap().as_str().to_string();
        if !variables.contains(&name) {
            variables.push(name);
        }
    }
    variables
}

pub fn available_fields(log_format: &str) -> Vec<String> {
    let mut fields = extract_variables(log_format);
    for field in ["status_type", "bytes_sent", "request_path"] {
        if !fields.iter().any(|known| known == field) {
            fields.push(field.to_string());
        }
    }
    fields
}

fn normalize_log_format(log_format: &str) -> String {
    match log_format {
        "combined" => LOG_FORMAT_COMBINED.to_string(),
        "common" => LOG_FORMAT_COMMON.to_string(),
        other => other.to_string(),
    }
}

fn directives(config: &str) -> Vec<Vec<String>> {
    let mut directives = Vec::new();
    let mut directive = Vec::new();
    let mut token = String::new();
    let mut quote = None;
    let mut escaped = false;
    let mut comment = false;

    for ch in config.chars() {
        if comment {
            if ch == '\n' {
                comment = false;
            }
            continue;
        }

        if let Some(quote_char) = quote {
            if escaped {
                token.push(ch);
                escaped = false;
            } else if ch == '\\' {
                token.push(ch);
                escaped = true;
            } else if ch == quote_char {
                quote = None;
            } else {
                token.push(ch);
            }
            continue;
        }

        match ch {
            '#' => {
                flush_token(&mut directive, &mut token);
                comment = true;
            }
            '\'' | '"' => quote = Some(ch),
            ';' => {
                flush_token(&mut directive, &mut token);
                if !directive.is_empty() {
                    directives.push(std::mem::take(&mut directive));
                }
            }
            '{' | '}' => {
                flush_token(&mut directive, &mut token);
                directive.clear();
            }
            ch if ch.is_whitespace() => flush_token(&mut directive, &mut token),
            _ => token.push(ch),
        }
    }

    directives
}

fn flush_token(directive: &mut Vec<String>, token: &mut String) {
    if !token.is_empty() {
        directive.push(std::mem::take(token));
    }
}

fn choose_access_log(access_logs: &[(String, String)]) -> NgxResult<(String, String)> {
    if !io::stdin().is_terminal() {
        return Err(boxed_error(
            "Multiple access logs detected. Use --access-log to choose one explicitly.",
        ));
    }

    println!("Multiple access logs detected in configuration:");
    for (idx, (path, _)) in access_logs.iter().enumerate() {
        println!("{}. {}", idx + 1, path);
    }

    loop {
        print!("Select access log file to process: ");
        io::stdout().flush()?;

        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        if let Ok(selected) = line.trim().parse::<usize>() {
            if (1..=access_logs.len()).contains(&selected) {
                return Ok(access_logs[selected - 1].clone());
            }
        }
    }
}
