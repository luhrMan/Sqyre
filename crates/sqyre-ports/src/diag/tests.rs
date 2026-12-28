//! The diag state is process-wide, so these tests run as one, in order.

use super::*;

#[test]
fn diag_writes_only_where_and_when_asked() {
    let dir = tempfile::tempdir().expect("tempdir");
    set_log_dir(None);
    set_disk_logging(Some(true));
    note("no folder yet");
    mark_site("before");
    assert_eq!(log_dir(), None);
    assert!(read_last_site().is_some_and(|l| l.ends_with("\tbefore")));

    set_log_dir(Some(dir.path().to_path_buf()));
    mark_site("startup");
    mark_site("frame");
    let last = fs::read_to_string(dir.path().join(LAST_SITE_FILE)).expect("last site");
    assert!(last.trim_end().ends_with("\tframe"), "{last}");
    assert_eq!(last.lines().count(), 1, "the last site is overwritten");
    let history = fs::read_to_string(dir.path().join(SITE_HISTORY_FILE)).expect("history");
    assert_eq!(history.lines().count(), 2);

    note("one");
    event_log("SQYRE_CAP=ok", &[("backend", "x11"), ("size", "1920x1080")]);
    cap_log("PORTAL", "denied", "");
    cap_log("PORTAL", "granted", "after retry");
    let log = fs::read_to_string(dir.path().join(DIAG_LOG_FILE)).expect("diag log");
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 4, "{log}");
    assert!(lines[0].ends_with(" one"));
    assert!(lines[1].ends_with(" SQYRE_CAP=ok backend=x11 size=1920x1080"));
    assert!(lines[2].ends_with(" SQYRE_PORTAL=denied"));
    assert!(lines[3].ends_with(" SQYRE_PORTAL=granted after retry"));

    set_disk_logging(Some(false));
    assert!(!disk_logging_enabled());
    note("not written");
    let after = fs::read_to_string(dir.path().join(DIAG_LOG_FILE)).expect("diag log");
    assert_eq!(after.lines().count(), 4);

    *LAST_SITE.lock() = None;
    assert!(
        read_last_site().is_some_and(|l| l.ends_with("\tframe")),
        "read back from file"
    );

    let long = vec![b'x'; MAX_LOG_BYTES as usize + 1];
    fs::write(dir.path().join(DIAG_LOG_FILE), long).expect("a long log");
    start(dir.path().to_path_buf());
    assert!(!dir.path().join(DIAG_LOG_FILE).exists());
    assert!(dir.path().join("diag.log.old").exists());
    let crashed = std::panic::catch_unwind(|| panic!("the crash"));
    assert!(crashed.is_err());
    let crash = fs::read_to_string(dir.path().join(CRASH_LOG_FILE)).expect("crash log");
    assert!(crash.contains("the crash"), "{crash}");
    assert!(crash.contains("\tframe"), "it names the last site: {crash}");

    set_disk_logging(None);
    assert_eq!(disk_logging_enabled(), crate::env::diag_files_requested());
    set_log_dir(None);
    assert!(!process_exiting());
    set_process_exiting();
    assert!(process_exiting());
}
