use crate::config_parser::LogPattern;
use serde_json::Value as JsonValue;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub enum FieldValue {
    Int(i64),
    Float(f64),
    Text(String),
    Null,
}

impl FieldValue {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            FieldValue::Int(value) => Some(*value as f64),
            FieldValue::Float(value) => Some(*value),
            FieldValue::Text(value) => value.parse().ok(),
            FieldValue::Null => None,
        }
    }

    pub fn as_string(&self) -> String {
        match self {
            FieldValue::Int(value) => value.to_string(),
            FieldValue::Float(value) => value.to_string(),
            FieldValue::Text(value) => value.clone(),
            FieldValue::Null => String::new(),
        }
    }

    pub fn truthy(&self) -> bool {
        match self {
            FieldValue::Int(value) => *value != 0,
            FieldValue::Float(value) => *value != 0.0,
            FieldValue::Text(value) => !value.is_empty() && value != "-" && value != "0",
            FieldValue::Null => false,
        }
    }
}

pub type Record = HashMap<String, FieldValue>;

pub fn parse_line(line: &str, pattern: &LogPattern, verbose: bool) -> Option<Record> {
    match pattern {
        LogPattern::Caddy => parse_caddy_line(line, verbose),
        LogPattern::Regex(regex) => {
            let captures = regex.captures(line.trim_end())?;
            let mut record = Record::new();

            for name in regex.capture_names().flatten() {
                if let Some(value) = captures.name(name) {
                    record.insert(
                        name.to_string(),
                        FieldValue::Text(value.as_str().to_string()),
                    );
                }
            }

            normalize_standard_record(record)
        }
    }
}

pub fn parse_lines<'a>(
    lines: impl IntoIterator<Item = &'a str>,
    pattern: &LogPattern,
    verbose: bool,
) -> Vec<Record> {
    lines
        .into_iter()
        .filter_map(|line| parse_line(line, pattern, verbose))
        .collect()
}

fn normalize_standard_record(mut record: Record) -> Option<Record> {
    if let Some(status) = parse_i64_field(record.get("status")) {
        record.insert("status".to_string(), FieldValue::Int(status));
        record.insert("status_type".to_string(), FieldValue::Int(status / 100));
    } else if record.contains_key("status") {
        return None;
    }

    if let Some(bytes) = parse_i64_field(record.get("body_bytes_sent")) {
        record.insert("body_bytes_sent".to_string(), FieldValue::Int(bytes));
        record.insert("bytes_sent".to_string(), FieldValue::Int(bytes));
    } else if record.contains_key("body_bytes_sent") {
        return None;
    }

    if let Some(request_time) = parse_f64_field(record.get("request_time")) {
        record.insert("request_time".to_string(), FieldValue::Float(request_time));
    } else if record.contains_key("request_time") {
        return None;
    }

    if !record.contains_key("request_path") {
        if let Some(path) = parse_request_path(&record) {
            record.insert("request_path".to_string(), FieldValue::Text(path));
        }
    }

    Some(record)
}

fn parse_i64_field(value: Option<&FieldValue>) -> Option<i64> {
    match value {
        Some(FieldValue::Int(value)) => Some(*value),
        Some(FieldValue::Float(value)) => Some(*value as i64),
        Some(FieldValue::Text(value)) if value.is_empty() || value == "-" => Some(0),
        Some(FieldValue::Text(value)) => value.parse().ok(),
        Some(FieldValue::Null) | None => None,
    }
}

fn parse_f64_field(value: Option<&FieldValue>) -> Option<f64> {
    match value {
        Some(FieldValue::Int(value)) => Some(*value as f64),
        Some(FieldValue::Float(value)) => Some(*value),
        Some(FieldValue::Text(value)) if value.is_empty() || value == "-" => Some(0.0),
        Some(FieldValue::Text(value)) => value.parse().ok(),
        Some(FieldValue::Null) | None => None,
    }
}

fn parse_caddy_line(line: &str, verbose: bool) -> Option<Record> {
    let json_start = if let Some(handled_pos) = line.find("handled request") {
        let start_after_marker = handled_pos + "handled request".len();
        line[start_after_marker..]
            .find('{')
            .map(|offset| start_after_marker + offset)
    } else {
        line.find('{')
    }?;

    let json_str = line[json_start..].trim();
    if !json_str.ends_with('}') {
        return None;
    }

    let entry: JsonValue = match serde_json::from_str(json_str) {
        Ok(value) => value,
        Err(error) => {
            warn_json_error(line, json_str, json_start, error, verbose);
            return None;
        }
    };

    let request = entry.get("request")?;
    let request_object = request.as_object()?;

    let method = json_string(request.get("method")).unwrap_or_else(|| "-".to_string());
    let uri = json_string(request.get("uri")).unwrap_or_else(|| "-".to_string());
    let status = json_i64(entry.get("status")).unwrap_or(0);
    let size = json_i64(entry.get("size"))
        .or_else(|| json_i64(entry.get("bytes_read")))
        .unwrap_or(0);
    let duration = json_f64(entry.get("duration")).unwrap_or(0.0);
    let headers = request.get("headers");

    let mut record = Record::new();
    record.insert(
        "remote_addr".to_string(),
        FieldValue::Text(
            json_string(request.get("remote_ip"))
                .or_else(|| json_string(request.get("client_ip")))
                .unwrap_or_else(|| "-".to_string()),
        ),
    );
    record.insert("remote_user".to_string(), FieldValue::Text("-".to_string()));
    record.insert(
        "time_local".to_string(),
        FieldValue::Text(json_string(entry.get("ts")).unwrap_or_else(|| "-".to_string())),
    );
    record.insert(
        "request".to_string(),
        FieldValue::Text(format!("{method} {uri} HTTP/1.1")),
    );
    record.insert("status".to_string(), FieldValue::Int(status));
    record.insert("status_type".to_string(), FieldValue::Int(status / 100));
    record.insert("body_bytes_sent".to_string(), FieldValue::Int(size));
    record.insert("bytes_sent".to_string(), FieldValue::Int(size));
    record.insert(
        "http_referer".to_string(),
        FieldValue::Text(header_value(headers, "Referer").unwrap_or_else(|| "-".to_string())),
    );
    record.insert(
        "http_user_agent".to_string(),
        FieldValue::Text(header_value(headers, "User-Agent").unwrap_or_else(|| "-".to_string())),
    );
    record.insert("request_uri".to_string(), FieldValue::Text(uri.clone()));
    record.insert("request_time".to_string(), FieldValue::Float(duration));
    record.insert(
        "host".to_string(),
        FieldValue::Text(json_string(request.get("host")).unwrap_or_else(|| "-".to_string())),
    );

    if let Some(path) = request_path_from_uri(&uri) {
        record.insert("request_path".to_string(), FieldValue::Text(path));
    }

    if request_object.is_empty() {
        return None;
    }

    Some(record)
}

fn warn_json_error(
    line: &str,
    json_str: &str,
    json_start: usize,
    error: serde_json::Error,
    verbose: bool,
) {
    let preview = if line.len() > 200 {
        format!("{}...", &line[..200])
    } else {
        line.to_string()
    };
    eprintln!(
        "WARNING: Error parsing log line: {error} - Line preview: {}",
        preview.trim_end()
    );

    if verbose {
        eprintln!("{}", "=".repeat(80));
        eprintln!("INFO: Detailed JSON parsing error: {error}");
        eprintln!(
            "INFO: Error position: line {}, column {}",
            error.line(),
            error.column()
        );
        eprintln!("INFO: Line length: {} characters", line.len());
        eprintln!("INFO: JSON start position: {json_start}");
        eprintln!("INFO: Extracted JSON length: {} characters", json_str.len());
        eprintln!("INFO: Complete line from beginning ({} chars):", line.len());
        eprintln!("{}", line.trim_end());
        eprintln!("INFO: Extracted JSON string ({} chars):", json_str.len());
        eprintln!("{json_str}");
        eprintln!("{}", "=".repeat(80));
    }
}

fn json_i64(value: Option<&JsonValue>) -> Option<i64> {
    match value? {
        JsonValue::Number(number) => number
            .as_i64()
            .or_else(|| number.as_u64().and_then(|value| i64::try_from(value).ok()))
            .or_else(|| number.as_f64().map(|value| value as i64)),
        JsonValue::String(value) if value.is_empty() || value == "-" => Some(0),
        JsonValue::String(value) => value.parse().ok(),
        _ => None,
    }
}

fn json_f64(value: Option<&JsonValue>) -> Option<f64> {
    match value? {
        JsonValue::Number(number) => number.as_f64(),
        JsonValue::String(value) if value.is_empty() || value == "-" => Some(0.0),
        JsonValue::String(value) => value.parse().ok(),
        _ => None,
    }
}

fn json_string(value: Option<&JsonValue>) -> Option<String> {
    match value? {
        JsonValue::String(value) => Some(value.clone()),
        JsonValue::Number(value) => Some(value.to_string()),
        JsonValue::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

fn header_value(headers: Option<&JsonValue>, name: &str) -> Option<String> {
    let headers = headers?.as_object()?;
    headers
        .get(name)
        .or_else(|| headers.get(&name.to_ascii_lowercase()))
        .and_then(|value| match value {
            JsonValue::Array(values) => values.first().and_then(|value| json_string(Some(value))),
            _ => json_string(Some(value)),
        })
}

fn parse_request_path(record: &Record) -> Option<String> {
    if let Some(FieldValue::Text(uri)) = record.get("request_uri") {
        return request_path_from_uri(uri);
    }

    let request = record.get("request")?.as_string();
    let parts: Vec<_> = request.split_whitespace().collect();
    if parts.len() < 2 {
        return None;
    }

    request_path_from_uri(parts[1])
}

pub fn request_path_from_uri(uri: &str) -> Option<String> {
    let uri = uri.trim();
    if uri.is_empty() || uri == "-" {
        return None;
    }

    let path_start = if let Some(scheme_pos) = uri.find("://") {
        let after_authority = &uri[scheme_pos + 3..];
        match after_authority.find('/') {
            Some(slash) => scheme_pos + 3 + slash,
            None => return Some("/".to_string()),
        }
    } else {
        0
    };

    let rest = &uri[path_start..];
    let path_end = rest.find(['?', '#']).unwrap_or(rest.len());
    let path = &rest[..path_end];

    if path.is_empty() {
        Some("/".to_string())
    } else {
        Some(path.to_string())
    }
}
