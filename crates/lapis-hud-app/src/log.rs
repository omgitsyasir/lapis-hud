//! A few lines about what happened, in the data folder. Never the token or the endpoint.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use crate::surface::LOG_FILE;

/// A log longer than this is started over.
const MAX_SIZE: u64 = 256 * 1024;

static FILE: OnceLock<Mutex<File>> = OnceLock::new();

/// Writes to `hud.log` in `folder` from now on. Without one, or if it can't be opened,
/// lines go to stderr.
pub fn init(folder: Option<&Path>) {
    match folder.map(open) {
        Some(Ok(file)) => {
            // Already set only if called twice.
            let _ = FILE.set(Mutex::new(file));
        }
        Some(Err(error)) => line(&format!("can't open the log: {error}")),
        None => {}
    }
}

fn open(folder: &Path) -> io::Result<File> {
    fs::create_dir_all(folder)?;
    let path = folder.join(LOG_FILE);
    if fs::metadata(&path).is_ok_and(|log| log.len() > MAX_SIZE) {
        File::create(&path)?;
    }
    OpenOptions::new().create(true).append(true).open(path)
}

pub fn line(message: &str) {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
    let text = format!("{} [{}] {message}\n", now.as_secs(), std::process::id());
    // There is nowhere left to say that logging failed.
    let _ = match FILE.get().and_then(|file| file.lock().ok()) {
        Some(mut file) => file.write_all(text.as_bytes()),
        None => io::stderr().write_all(text.as_bytes()),
    };
}

/// Puts panics in the log, as a companion's stderr is closed.
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|panic| line(&format!("panic: {panic}"))));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_is_appended_to_until_it_is_too_long() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path().join("data");
        let path = data.join("hud.log");
        open(&data).unwrap().write_all(b"first\n").unwrap();
        open(&data).unwrap().write_all(b"second\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "first\nsecond\n");

        fs::write(&path, vec![b'a'; MAX_SIZE as usize + 1]).unwrap();
        open(&data).unwrap();

        assert_eq!(fs::metadata(&path).unwrap().len(), 0);
    }
}
