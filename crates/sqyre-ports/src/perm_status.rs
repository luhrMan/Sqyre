//! Where one permission stands: the probe decides it, Settings shows it.

/// Where one permission stands on this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermStatus {
    Granted,
    Needed,
    Checking,
    NotRequired,
    Unavailable,
    /// The state could not be read.
    Unknown,
}

impl PermStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Granted => "Granted",
            Self::Needed => "Needed",
            Self::Checking => "Checking…",
            Self::NotRequired => "Not required",
            Self::Unavailable => "Unavailable",
            Self::Unknown => "Unknown",
        }
    }
}
