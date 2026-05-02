use ngxtop::follow;
use std::fs::{self, File};
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[test]
fn detects_inode_change() {
    let dir = temp_dir();
    let log_file = dir.join("test.log");
    fs::write(&log_file, "Initial log entry\n").unwrap();

    let opened = follow::open_file_with_retry(&log_file, 1).unwrap().unwrap();
    drop(opened.file);

    fs::rename(&log_file, dir.join("test.log.1")).unwrap();
    fs::write(&log_file, "New log file after rotation\n").unwrap();

    assert!(follow::should_reopen_file(
        &log_file,
        opened.inode,
        opened.size
    ));

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn detects_significant_size_decrease() {
    let dir = temp_dir();
    let log_file = dir.join("test.log");
    fs::write(&log_file, "A".repeat(2000)).unwrap();

    let opened = follow::open_file_with_retry(&log_file, 1).unwrap().unwrap();
    drop(opened.file);

    fs::write(&log_file, "Small file\n").unwrap();

    assert!(follow::should_reopen_file(
        &log_file,
        opened.inode,
        opened.size
    ));

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ignores_normal_growth() {
    let dir = temp_dir();
    let log_file = dir.join("test.log");
    fs::write(&log_file, "Initial log entry\n").unwrap();

    let opened = follow::open_file_with_retry(&log_file, 1).unwrap().unwrap();
    drop(opened.file);

    let mut file = File::options().append(true).open(&log_file).unwrap();
    writeln!(file, "New log entry").unwrap();

    assert!(!follow::should_reopen_file(
        &log_file,
        opened.inode,
        opened.size
    ));

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn detects_missing_file() {
    let dir = temp_dir();
    let log_file = dir.join("test.log");
    fs::write(&log_file, "Initial log entry\n").unwrap();

    let opened = follow::open_file_with_retry(&log_file, 1).unwrap().unwrap();
    drop(opened.file);
    fs::remove_file(&log_file).unwrap();

    assert!(follow::should_reopen_file(
        &log_file,
        opened.inode,
        opened.size
    ));

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn opens_file_with_retry() {
    let dir = temp_dir();
    let log_file = dir.join("test.log");
    fs::write(&log_file, "Initial log entry\n").unwrap();

    let opened = follow::open_file_with_retry(&log_file, 2).unwrap();
    assert!(opened.is_some());

    let missing = follow::open_file_with_retry(&dir.join("missing.log"), 1).unwrap();
    assert!(missing.is_none());

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rotation_signal_flag_round_trips() {
    follow::clear_rotation_signal();
    assert!(!follow::check_rotation_signal());

    follow::mark_rotation_requested();
    assert!(follow::check_rotation_signal());

    follow::clear_rotation_signal();
    assert!(!follow::check_rotation_signal());
}

fn temp_dir() -> std::path::PathBuf {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "ngxtop-rust-test-{}-{now}-{counter}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    dir
}
