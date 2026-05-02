use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

#[derive(Debug)]
pub struct OpenedFile {
    pub file: File,
    pub inode: u64,
    pub size: u64,
}

static ROTATION_REQUESTED: OnceLock<Arc<AtomicBool>> = OnceLock::new();

pub fn rotation_flag() -> Arc<AtomicBool> {
    ROTATION_REQUESTED
        .get_or_init(|| Arc::new(AtomicBool::new(false)))
        .clone()
}

pub fn mark_rotation_requested() {
    rotation_flag().store(true, Ordering::SeqCst);
}

pub fn check_rotation_signal() -> bool {
    rotation_flag().load(Ordering::SeqCst)
}

pub fn clear_rotation_signal() {
    rotation_flag().store(false, Ordering::SeqCst);
}

pub fn should_reopen_file(path: &Path, current_inode: u64, current_size: u64) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return true;
    };

    let new_inode = inode(&metadata);
    let new_size = metadata.len();

    if current_inode != 0 && new_inode != current_inode {
        return true;
    }

    new_size + 1000 < current_size
}

pub fn open_file_with_retry(path: &Path, max_retries: usize) -> io::Result<Option<OpenedFile>> {
    for attempt in 0..max_retries {
        match fs::metadata(path).and_then(|metadata| {
            let file = File::open(path)?;
            Ok(OpenedFile {
                inode: inode(&metadata),
                size: metadata.len(),
                file,
            })
        }) {
            Ok(opened) => return Ok(Some(opened)),
            Err(error) if attempt + 1 < max_retries => {
                eprintln!(
                    "WARNING: Failed to open {} (attempt {}/{}): {}",
                    path.display(),
                    attempt + 1,
                    max_retries,
                    error
                );
                let wait_time = Duration::from_millis(100 * (1 << attempt));
                thread::sleep(wait_time);
            }
            Err(_) => return Ok(None),
        }
    }

    Ok(None)
}

#[cfg(unix)]
fn inode(metadata: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    metadata.ino()
}

#[cfg(not(unix))]
fn inode(_: &fs::Metadata) -> u64 {
    0
}
