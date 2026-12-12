//! Screen Cap saves: timestamped PNGs in `images/ScreenCap`.

use crate::{is_safe_fs_entity_name, screen_cap_path, PersistError, Result};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Write `png` as `images/ScreenCap/{YYYYMMDD_HHMMSS}_{name}.png` (UTC);
/// returns the file's path.
pub fn save_screen_cap(name: &str, png: &[u8]) -> Result<PathBuf> {
    if !is_safe_fs_entity_name(name) {
        return Err(PersistError::UnsafePath(format!(
            "screen cap name {name:?}"
        )));
    }
    let dir = screen_cap_path();
    std::fs::create_dir_all(&dir)?;
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let path = dir.join(format!("{}_{name}.png", utc_stamp(secs)));
    std::fs::write(&path, png)?;
    Ok(path)
}

/// `YYYYMMDD_HHMMSS` for `secs` after the Unix epoch, in UTC (civil date
/// from days, after Howard Hinnant's `civil_from_days`).
fn utc_stamp(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let day_secs = secs.rem_euclid(86_400) as u32;
    let (hh, mm, ss) = (day_secs / 3600, (day_secs % 3600) / 60, day_secs % 60);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}{m:02}{d:02}_{hh:02}{mm:02}{ss:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_stamps_read_as_dates() {
        assert_eq!(utc_stamp(0), "19700101_000000");
        assert_eq!(utc_stamp(951_782_400), "20000229_000000");
        assert_eq!(utc_stamp(1_767_225_599), "20251231_235959");
    }

    #[test]
    fn a_screen_cap_lands_in_the_screen_cap_folder() {
        let dir = tempfile::tempdir().unwrap();
        crate::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            let path = save_screen_cap("Area", b"png").unwrap();
            assert_eq!(path.parent().unwrap(), screen_cap_path());
            assert!(path.to_string_lossy().ends_with("_Area.png"));
            assert_eq!(std::fs::read(&path).unwrap(), b"png");
            assert!(save_screen_cap("../x", b"png").is_err());
        });
    }
}
