//! The diag façade: best-effort native diagnostics.
//!
//! [`note`] writes a line to stderr, and to [`DIAG_LOG_FILE`] when disk
//! logging is on. [`mark_site`] records the last code site before a hard
//! abort in [`LAST_SITE_FILE`], so it survives a crash the panic hook never
//! sees. Nothing is written to disk until the app names the log folder
//! ([`set_log_dir`]).
//!
//! Never log restore tokens, typed text or clipboard contents.
//!
//! Its state is plain data in statics: a process has one log folder.

use parking_lot::Mutex;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The one-line file holding the last code site marked.
pub const LAST_SITE_FILE: &str = "last_site.txt";
/// Every site marked, appended.
pub const SITE_HISTORY_FILE: &str = "site_hist.txt";
/// The diagnostic log, appended when disk logging is on.
pub const DIAG_LOG_FILE: &str = "diag.log";

/// Every panic, appended with its backtrace.
pub const CRASH_LOG_FILE: &str = "crash.log";
/// An appended log over this is set aside as `{name}.old` at startup.
const MAX_LOG_BYTES: u64 = 4 * 1024 * 1024;

static LOG_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
static LAST_SITE: Mutex<Option<String>> = Mutex::new(None);
/// `None` follows `SQYRE_DIAG`; `Some` overrides it.
static DISK_OVERRIDE: Mutex<Option<bool>> = Mutex::new(None);
static PROCESS_EXITING: AtomicBool = AtomicBool::new(false);

/// The folder diag files go to; `None` writes none. The app calls it once at
/// startup with its data folder.
pub fn set_log_dir(dir: Option<PathBuf>) {
    *LOG_DIR.lock() = dir;
}

/// Start logging to `dir` for this run: set aside the logs that have grown
/// long, and write every panic to [`CRASH_LOG_FILE`]. Called once.
pub fn start(dir: PathBuf) {
    for name in [DIAG_LOG_FILE, SITE_HISTORY_FILE, CRASH_LOG_FILE] {
        let path = dir.join(name);
        if fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_LOG_BYTES) {
            // Best effort, as every log write is.
            let _ = fs::rename(&path, dir.join(format!("{name}.old")));
        }
    }
    set_log_dir(Some(dir));
    let print_panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        print_panic(info);
        write_crash(&info.to_string());
    }));
}

/// Append a panic, the last site and the stack to [`CRASH_LOG_FILE`].
fn write_crash(panic: &str) {
    let site = read_last_site().unwrap_or_else(|| "(none)".to_string());
    let stack = std::backtrace::Backtrace::force_capture();
    if let Some(dir) = log_dir() {
        let text = format!("---- {}\n{panic}\nlast site: {site}\n{stack}", stamp());
        write_file(&dir.join(CRASH_LOG_FILE), &text, true);
    }
}

/// The folder diag files go to, when one is set.
pub fn log_dir() -> Option<PathBuf> {
    LOG_DIR.lock().clone()
}

/// Turn disk logging on or off; `None` follows `SQYRE_DIAG` again.
pub fn set_disk_logging(enabled: Option<bool>) {
    *DISK_OVERRIDE.lock() = enabled;
}

/// Whether [`note`] appends to [`DIAG_LOG_FILE`].
pub fn disk_logging_enabled() -> bool {
    let forced = *DISK_OVERRIDE.lock();
    forced.unwrap_or_else(crate::env::diag_files_requested)
}

/// Mark that the process is quitting, so teardown can skip blocking joins.
pub fn set_process_exiting() {
    PROCESS_EXITING.store(true, Ordering::SeqCst);
}

pub fn process_exiting() -> bool {
    PROCESS_EXITING.load(Ordering::SeqCst)
}

fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

/// Best effort: a diag file that cannot be written is skipped, since there
/// is nowhere left to report it.
fn write_file(path: &Path, line: &str, append: bool) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(append)
        .truncate(!append)
        .open(path);
    if let Ok(mut file) = file {
        let _ = writeln!(file, "{line}");
    }
}

/// Record the code site the process is at, in memory and in
/// [`LAST_SITE_FILE`], and append it to [`SITE_HISTORY_FILE`].
pub fn mark_site(site: &str) {
    let line = format!("{}\t{site}", stamp());
    *LAST_SITE.lock() = Some(line.clone());
    if let Some(dir) = log_dir() {
        write_file(&dir.join(LAST_SITE_FILE), &line, false);
        write_file(&dir.join(SITE_HISTORY_FILE), &line, true);
    }
}

/// The last site marked: in memory, else the first line of
/// [`LAST_SITE_FILE`] (a site from before a crash).
pub fn read_last_site() -> Option<String> {
    if let Some(line) = LAST_SITE.lock().clone() {
        return Some(line);
    }
    let text = fs::read_to_string(log_dir()?.join(LAST_SITE_FILE)).ok()?;
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| line.to_string())
}

/// A diagnostic line on stderr, and in [`DIAG_LOG_FILE`] when disk logging
/// is on.
pub fn note(message: &str) {
    let line = format!("{} {message}", stamp());
    eprintln!("sqyre: {line}");
    if disk_logging_enabled() {
        if let Some(dir) = log_dir() {
            write_file(&dir.join(DIAG_LOG_FILE), &line, true);
        }
    }
}

/// A stable `prefix key=value …` line.
pub fn event_log(prefix: &str, fields: &[(&str, &str)]) {
    let pairs: Vec<String> = fields.iter().map(|(k, v)| format!("{k}={v}")).collect();
    note(&format!("{prefix} {}", pairs.join(" ")));
}

/// A `SQYRE_{category}={status} detail` line.
pub fn cap_log(category: &str, status: &str, detail: &str) {
    let head = format!("SQYRE_{category}={status}");
    if detail.is_empty() {
        note(&head);
    } else {
        note(&format!("{head} {detail}"));
    }
}

#[cfg(test)]
mod tests;
