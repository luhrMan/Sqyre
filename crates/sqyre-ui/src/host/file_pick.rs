//! What a native file picker was opened for, so the shell can route the result.

/// The panel / field a file or folder pick belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickPurpose {
    IconVariant,
    MaskImage,
    RestoreBackup,
    SqyreLocation,
    HostSqyreLocation,
    FinishSound,
    AddSound,
    DeleteSound,
    BackupDir,
}
