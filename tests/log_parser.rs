use ngxtop::config_parser::build_pattern;
use ngxtop::log_parser::{parse_line, parse_lines, FieldValue};

const NGINX_COMBINED_LOG: &str = r#"192.168.1.1 - - [25/Mar/2025:11:30:51 +0000] "GET /index.html?x=1 HTTP/1.1" 200 1234 "http://example.com" "Mozilla/5.0""#;

const CADDY_JSON_LOG: &str = r#"2025/03/25 11:30:51.092 INFO    http.log.access.log2    handled request {"request": {"remote_ip": "66.249.79.162", "remote_port": "51574", "client_ip": "66.249.79.162", "proto": "HTTP/2.0", "method": "GET", "host": "example.com", "uri": "/index.html", "headers": {"Accept-Encoding": ["gzip, deflate, br"], "User-Agent": ["Mozilla/5.0 (Linux; Android 6.0.1)"]}}, "bytes_read": 0, "user_id": "", "duration": 4.116943506, "size": 16818, "status": 200}"#;

#[test]
fn parses_nginx_combined_log() {
    let pattern = build_pattern("combined").unwrap();
    let record = parse_line(NGINX_COMBINED_LOG, &pattern, false).expect("record");

    assert_eq!(
        record.get("remote_addr"),
        Some(&FieldValue::Text("192.168.1.1".to_string()))
    );
    assert_eq!(record.get("status"), Some(&FieldValue::Int(200)));
    assert_eq!(record.get("bytes_sent"), Some(&FieldValue::Int(1234)));
    assert_eq!(record.get("status_type"), Some(&FieldValue::Int(2)));
    assert_eq!(
        record.get("request_path"),
        Some(&FieldValue::Text("/index.html".to_string()))
    );
}

#[test]
fn parses_caddy_log() {
    let pattern = build_pattern("caddy").unwrap();
    let record = parse_line(CADDY_JSON_LOG, &pattern, false).expect("record");

    assert_eq!(
        record.get("remote_addr"),
        Some(&FieldValue::Text("66.249.79.162".to_string()))
    );
    assert_eq!(record.get("status"), Some(&FieldValue::Int(200)));
    assert_eq!(record.get("body_bytes_sent"), Some(&FieldValue::Int(16818)));
    assert_eq!(record.get("bytes_sent"), Some(&FieldValue::Int(16818)));
    assert_eq!(
        record.get("request"),
        Some(&FieldValue::Text("GET /index.html HTTP/1.1".to_string()))
    );
    assert_eq!(record.get("status_type"), Some(&FieldValue::Int(2)));
    assert_eq!(
        record.get("request_path"),
        Some(&FieldValue::Text("/index.html".to_string()))
    );
    assert_eq!(
        record.get("host"),
        Some(&FieldValue::Text("example.com".to_string()))
    );
}

#[test]
fn skips_invalid_and_truncated_caddy_json() {
    let pattern = build_pattern("caddy").unwrap();
    let lines = [
        "Invalid JSON data",
        r#"2025/03/25 11:30:51.092 INFO http.log.access.log2 handled request {"request": {"remote_ip": "127.0.0.1", "method": "GET""#,
        r#"2025/03/25 11:30:51.093 INFO http.log.access.log2 handled request {"request": {"remote_ip": "127.0.0.2", "method": "POST", "uri": "/api", "host": "example.com"}, "status": 201, "size": 100}"#,
    ];

    let records = parse_lines(lines.iter().copied(), &pattern, false);
    assert_eq!(records.len(), 1);
    assert_eq!(
        records[0].get("remote_addr"),
        Some(&FieldValue::Text("127.0.0.2".to_string()))
    );
    assert_eq!(records[0].get("status"), Some(&FieldValue::Int(201)));
}

#[test]
fn extracts_json_after_handled_request_marker() {
    let pattern = build_pattern("caddy").unwrap();
    let lines = [
        r#"2025/06/26 07:07:38.690 INFO http.log.access.log10 handled request {"request": {"remote_ip": "71.47.115.218", "headers": {"Sec-Ch-Ua": ["\"Not {A;Brand}\";v=\"24\""], "User-Agent": ["Mozilla/5.0"]}, "uri": "/test"}, "status": 200, "size": 47875}"#,
    ];

    let records = parse_lines(lines.iter().copied(), &pattern, false);
    assert_eq!(records.len(), 1);
    assert_eq!(
        records[0].get("remote_addr"),
        Some(&FieldValue::Text("71.47.115.218".to_string()))
    );
    assert_eq!(
        records[0].get("body_bytes_sent"),
        Some(&FieldValue::Int(47875))
    );
}

#[test]
fn parses_fixture_caddy_log() {
    let pattern = build_pattern("caddy").unwrap();
    let fixture = include_str!("fixtures/caddy_sample.log");
    let records = parse_lines(fixture.lines(), &pattern, false);

    assert_eq!(records.len(), 5);
    assert_eq!(
        records
            .iter()
            .filter(|record| record.get("status") == Some(&FieldValue::Int(200)))
            .count(),
        2
    );
    assert_eq!(
        records
            .iter()
            .filter(|record| record.get("status") == Some(&FieldValue::Int(201)))
            .count(),
        1
    );
    assert_eq!(
        records
            .iter()
            .filter(|record| record.get("status") == Some(&FieldValue::Int(204)))
            .count(),
        1
    );
    assert_eq!(
        records
            .iter()
            .filter(|record| record.get("status") == Some(&FieldValue::Int(404)))
            .count(),
        1
    );
}
