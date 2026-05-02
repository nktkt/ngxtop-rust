use std::process::Command;

#[test]
fn reports_caddy_fixture_in_no_follow_mode() {
    let output = Command::new(env!("CARGO_BIN_EXE_ngxtop"))
        .args([
            "--no-follow",
            "-l",
            "tests/fixtures/caddy_sample.log",
            "-f",
            "caddy",
        ])
        .output()
        .expect("run ngxtop");

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("5 records processed"));
    assert!(stdout.contains("Summary:"));
    assert!(stdout.contains("Detailed:"));
    assert!(stdout.contains("/blog/article-not-found"));
}

#[test]
fn applies_filter_and_top_command() {
    let output = Command::new(env!("CARGO_BIN_EXE_ngxtop"))
        .args([
            "--no-follow",
            "-l",
            "tests/fixtures/caddy_sample.log",
            "-f",
            "caddy",
            "top",
            "request_path",
            "--filter",
            "status >= 400",
        ])
        .output()
        .expect("run ngxtop");

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("1 records processed"));
    assert!(stdout.contains("/blog/article-not-found"));
}

#[test]
fn supports_richer_filter_expression() {
    let output = Command::new(env!("CARGO_BIN_EXE_ngxtop"))
        .args([
            "--no-follow",
            "-l",
            "tests/fixtures/caddy_sample.log",
            "-f",
            "caddy",
            "-i",
            "status // 100 == 2 and request_path.upper().contains('V1')",
            "print",
            "request_path",
            "status",
        ])
        .output()
        .expect("run ngxtop");

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("2 records processed"));
    assert!(stdout.contains("/v1/users"));
    assert!(stdout.contains("/v1/sessions/12345"));
}

#[test]
fn debug_prints_line_and_record() {
    let output = Command::new(env!("CARGO_BIN_EXE_ngxtop"))
        .args([
            "--no-follow",
            "-d",
            "-l",
            "tests/fixtures/caddy_sample.log",
            "-f",
            "caddy",
            "-n",
            "1",
        ])
        .output()
        .expect("run ngxtop");

    assert!(output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("line:"));
    assert!(stderr.contains("parsed record:"));
    assert!(stderr.contains("remote_addr"));
}

#[test]
fn supports_avg_sum_and_query_commands() {
    let avg = Command::new(env!("CARGO_BIN_EXE_ngxtop"))
        .args([
            "--no-follow",
            "-l",
            "tests/fixtures/caddy_sample.log",
            "-f",
            "caddy",
            "avg",
            "bytes_sent",
        ])
        .output()
        .expect("run avg");
    assert!(avg.status.success());
    assert!(String::from_utf8_lossy(&avg.stdout).contains("avg(bytes_sent)"));

    let sum = Command::new(env!("CARGO_BIN_EXE_ngxtop"))
        .args([
            "--no-follow",
            "-l",
            "tests/fixtures/caddy_sample.log",
            "-f",
            "caddy",
            "sum",
            "bytes_sent",
        ])
        .output()
        .expect("run sum");
    assert!(sum.status.success());
    assert!(String::from_utf8_lossy(&sum.stdout).contains("47162"));

    let query = Command::new(env!("CARGO_BIN_EXE_ngxtop"))
        .args([
            "--no-follow",
            "-l",
            "tests/fixtures/caddy_sample.log",
            "-f",
            "caddy",
            "query",
            "SELECT status, count(1) AS count FROM log GROUP BY status ORDER BY count DESC",
        ])
        .output()
        .expect("run query");
    assert!(query.status.success());
    let query_stdout = String::from_utf8_lossy(&query.stdout);
    assert!(query_stdout.contains("status"));
    assert!(query_stdout.contains("200"));
}
