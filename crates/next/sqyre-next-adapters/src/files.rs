//! The file picker and folder reveal over the platform: `rfd` dialogs
//! on the desktop, the Android shell's document picks and App info
//! screen there. A pick blocks until answered; the app runs it on a
//! job, never in a frame.

use std::path::Path;
#[cfg(any(target_os = "linux", test))]
use std::path::PathBuf;
use std::sync::Arc;

use sqyre_next_ports::{
    FilePickError, FilePickRequest, FilePicker, PathRevealer, PickOutcome, RevealError,
};

#[cfg(target_os = "android")]
fn backend(
    op: &'static str,
    source: impl std::error::Error + Send + Sync + 'static,
) -> FilePickError {
    FilePickError::Backend {
        op,
        source: Arc::new(source),
    }
}

fn reveal_backend(
    op: &'static str,
    source: impl std::error::Error + Send + Sync + 'static,
) -> RevealError {
    RevealError::Backend {
        op,
        source: Arc::new(source),
    }
}

/// The native file and folder pickers.
#[derive(Debug, Default, Clone)]
pub struct OsFilePicker {
    #[cfg(target_os = "android")]
    picks: crate::shell::DocumentPicks,
}

impl OsFilePicker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Android only: begin a document pick and wait on the job thread
    /// for the shell's answer. The store is the one the app's
    /// `ShellEvents` completes into.
    #[cfg(target_os = "android")]
    fn pick_document(&self, request: &FilePickRequest) -> Result<PickOutcome, FilePickError> {
        let id = self.picks.begin();
        sqyre_android::bridge::pick_document(id, request.filter.mime_types())
            .map_err(|e| backend("open the document picker", e))?;
        loop {
            match self.picks.take() {
                Some(Some(path)) => return Ok(PickOutcome::Picked(path)),
                Some(None) => return Ok(PickOutcome::Cancelled),
                None => std::thread::sleep(std::time::Duration::from_millis(25)),
            }
        }
    }
}

#[cfg(not(target_os = "android"))]
impl OsFilePicker {
    fn dialog(request: &FilePickRequest) -> rfd::FileDialog {
        let mut dialog = rfd::FileDialog::new().set_title(&request.title);
        if let Some(dir) = &request.start_dir {
            dialog = dialog.set_directory(dir);
        }
        dialog
    }
}

impl FilePicker for OsFilePicker {
    fn pick_file(&self, request: &FilePickRequest) -> Result<PickOutcome, FilePickError> {
        #[cfg(target_os = "android")]
        {
            self.pick_document(request)
        }
        #[cfg(not(target_os = "android"))]
        {
            let dialog = Self::dialog(request);
            let picked = match request.filter {
                sqyre_next_ports::FileFilter::Images => dialog
                    .add_filter("Images", &["png", "jpg", "jpeg", "bmp"])
                    .pick_file(),
                sqyre_next_ports::FileFilter::Zip => {
                    dialog.add_filter("Zip archive", &["zip"]).pick_file()
                }
                sqyre_next_ports::FileFilter::Audio => {
                    dialog.add_filter("Audio", &["mp3"]).pick_file()
                }
            };
            Ok(match picked {
                Some(path) => PickOutcome::Picked(path),
                None => PickOutcome::Cancelled,
            })
        }
    }

    fn pick_folder(&self, request: &FilePickRequest) -> Result<PickOutcome, FilePickError> {
        // SAF folders are content trees std::fs cannot open: desktop only.
        #[cfg(target_os = "android")]
        {
            let _ = request;
            Err(FilePickError::Unsupported)
        }
        #[cfg(not(target_os = "android"))]
        {
            let picked = Self::dialog(request).pick_folder();
            Ok(match picked {
                Some(path) => PickOutcome::Picked(path),
                None => PickOutcome::Cancelled,
            })
        }
    }
}

/// Opens a folder (or, on Android, a package's App info screen) in the
/// platform's file manager.
#[derive(Debug, Default, Clone, Copy)]
pub struct OsPathRevealer;

impl PathRevealer for OsPathRevealer {
    fn reveal(&self, path: &Path) -> Result<(), RevealError> {
        #[cfg(target_os = "android")]
        {
            let package = path.to_str().ok_or_else(|| {
                reveal_backend(
                    "open app info",
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "package name is not text",
                    ),
                )
            })?;
            sqyre_android::bridge::open_app_info(package)
                .map_err(|e| reveal_backend("open app info", e))
        }
        #[cfg(target_os = "linux")]
        {
            reveal_desktop(path, |dir| {
                checked_status(std::process::Command::new("xdg-open").arg(dir))
            })
        }
        #[cfg(target_os = "windows")]
        {
            reveal_desktop(path, |target| {
                let arg = explorer_arg(target, target.is_dir());
                match std::process::Command::new("explorer").arg(arg).spawn() {
                    Ok(child) => {
                        drop(child);
                        Ok(())
                    }
                    Err(e) => Err(e),
                }
            })
        }
        #[cfg(not(any(target_os = "android", target_os = "linux", target_os = "windows")))]
        {
            let _ = path;
            Err(RevealError::Unsupported)
        }
    }
}

/// The desktop reveal both platforms share: validate the path, then
/// hand it to the platform's opener.
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn reveal_desktop(
    path: &Path,
    open: impl FnOnce(&Path) -> Result<(), std::io::Error>,
) -> Result<(), RevealError> {
    if path.as_os_str().is_empty() {
        return Err(RevealError::EmptyPath);
    }
    if !path.exists() {
        return Err(RevealError::NotFound {
            path: path.to_path_buf(),
        });
    }
    #[cfg(target_os = "linux")]
    let target = reveal_directory(path, path.is_dir())?;
    #[cfg(target_os = "windows")]
    let target = path.to_path_buf();
    open(&target).map_err(|e| reveal_backend("open the file manager", e))
}

/// The directory the file manager shows: the path itself when it is a
/// directory, its parent when it is a file.
#[cfg(any(target_os = "linux", test))]
fn reveal_directory(path: &Path, is_dir: bool) -> Result<PathBuf, RevealError> {
    if is_dir {
        return Ok(path.to_path_buf());
    }
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => Ok(parent.to_path_buf()),
        _ => Err(RevealError::NoParent {
            path: path.to_path_buf(),
        }),
    }
}

/// Explorer argument: a directory path, or `/select,<file>` so the
/// file is highlighted.
#[cfg(any(target_os = "windows", test))]
fn explorer_arg(path: &Path, is_dir: bool) -> String {
    if is_dir {
        path.display().to_string()
    } else {
        format!("/select,{}", path.display())
    }
}

/// Run an opener to completion (xdg-open hands off and exits) and
/// report a failed launch or exit as the backend cause.
#[cfg(target_os = "linux")]
fn checked_status(command: &mut std::process::Command) -> Result<(), std::io::Error> {
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("file manager exited {status}"),
        )),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_directory_reveals_itself_and_a_file_its_parent() {
        let dir = Path::new("/games/farm");
        assert_eq!(reveal_directory(dir, true).expect("dir"), dir);
        let file = Path::new("/games/farm/farm.exe");
        assert_eq!(
            reveal_directory(file, false).expect("parent"),
            PathBuf::from("/games/farm")
        );
        assert!(matches!(
            reveal_directory(Path::new("farm.exe"), false),
            Err(RevealError::NoParent { .. })
        ));
    }

    #[test]
    fn explorer_selects_a_file_and_opens_a_directory() {
        assert_eq!(explorer_arg(Path::new("/games/farm"), true), "/games/farm");
        assert_eq!(
            explorer_arg(Path::new("/games/farm/farm.exe"), false),
            "/select,/games/farm/farm.exe"
        );
    }
}
