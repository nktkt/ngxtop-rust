use ngxtop::config_parser;

#[test]
fn parses_log_formats() {
    let config = r#"
        http {
            log_format  main  '$remote_addr - $remote_user [$time_local] "$request" '
                              "$status $body_bytes_sent '$http_referer' "
                              '"$http_user_agent" "$http_x_forwarded_for"';
            log_format  'te st'  $remote_addr;
        }
    "#;

    let formats = config_parser::get_log_formats(config);
    let main = formats
        .iter()
        .find(|(name, _)| name == "main")
        .map(|(_, value)| value)
        .expect("main format");

    assert!(main.contains("'$http_referer'"));
    assert!(formats.iter().any(|(name, _)| name == "te st"));
}

#[test]
fn parses_access_logs_without_format() {
    let config = r#"
        http {
            access_log /var/log/nginx/access.log;
            access_log syslog:server=address combined;
            # access_log commented;
            server {
                location / {
                    access_log /path/to/log gzip=1;
                }
            }
        }
    "#;

    let logs = config_parser::get_access_logs(config);
    assert_eq!(logs.len(), 2);
    assert!(logs.contains(&(
        "/var/log/nginx/access.log".to_string(),
        "combined".to_string()
    )));
    assert!(logs.contains(&("/path/to/log".to_string(), "combined".to_string())));
}

#[test]
fn parses_access_logs_with_format_name() {
    let config = r#"
        http {
            access_log /path/to/main.log main gzip=5 buffer=32k flush=1m;
            server {
                access_log /path/to/test.log 'te st';
            }
        }
    "#;

    let logs = config_parser::get_access_logs(config);
    assert_eq!(logs.len(), 2);
    assert!(logs.contains(&("/path/to/main.log".to_string(), "main".to_string())));
    assert!(logs.contains(&("/path/to/test.log".to_string(), "te st".to_string())));
}

#[test]
fn caddy_variables_include_derived_fields() {
    let variables = config_parser::extract_variables("caddy");
    for expected in [
        "remote_addr",
        "status",
        "request",
        "body_bytes_sent",
        "http_referer",
        "http_user_agent",
        "request_time",
        "request_path",
        "host",
    ] {
        assert!(variables.contains(&expected.to_string()));
    }
}
