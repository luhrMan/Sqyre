//! Desktop capability probe — structured JSON for agents and CI.

#[cfg(any(test, target_os = "android"))]
mod android_rows;
mod capability;
mod capture;
mod checksum;
mod env;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod hotkeys;
mod input;
#[cfg(target_os = "linux")]
mod linux_portal;
mod outline_grab;
mod permissions;
mod permissions_panel;
mod settings;
mod window_list;

use serde::Serialize;
use sqyre_capture::LinuxSessionKind;
use sqyre_ports::diag::event_log;
use sqyre_ports::diag::LogType;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use web_time::Instant as WebInstant;

pub use capability::Capability;
pub use checksum::fnv1a_hex;
pub use permissions::user_can_open_evdev;
pub use permissions_panel::{
    build_permission_items, PermStatus, PermissionItem, PermissionSection,
};
pub use settings::{
    open_fix, open_system_shortcuts, permissions_epoch, portal_session, probe_permissions,
    request_share_screen, revoke_portal_grants, system_shortcuts_button, PermissionFix,
    PermissionRow, PermissionsEpoch, ProbeError,
};

/// Result of one capability check.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CapStatus {
    Ok,
    Fail,
    Skip,
    Pending,
}

/// Per-capability probe output (flat JSON object per key in the report map).
#[derive(Debug, Clone, Serialize)]
pub struct CapabilityResult {
    pub status: CapStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checksum: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
}

impl Default for CapabilityResult {
    fn default() -> Self {
        Self {
            status: CapStatus::Fail,
            backend: None,
            error: None,
            reason: None,
            ms: None,
            size: None,
            checksum: None,
            count: None,
        }
    }
}

impl CapabilityResult {
    fn ok() -> Self {
        Self {
            status: CapStatus::Ok,
            ..Self::default()
        }
    }

    /// Ok, over `backend`.
    fn ok_on(backend: impl Into<String>) -> Self {
        Self {
            backend: Some(backend.into()),
            ..Self::ok()
        }
    }

    fn fail(error: impl Into<String>) -> Self {
        Self {
            status: CapStatus::Fail,
            error: Some(error.into()),
            ..Self::default()
        }
    }

    fn skip(reason: impl Into<String>) -> Self {
        Self {
            status: CapStatus::Skip,
            reason: Some(reason.into()),
            ..Self::default()
        }
    }

    fn pending(reason: impl Into<String>) -> Self {
        Self {
            status: CapStatus::Pending,
            reason: Some(reason.into()),
            ..Self::default()
        }
    }
}

/// Which kind of desktop session the probe ran in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKind {
    Linux(LinuxSessionKind),
    Windows,
    /// A target with no desktop session probe (Android).
    Other,
}

impl SessionKind {
    /// The report's `session.type` string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Linux(kind) => kind.as_str(),
            Self::Windows => "windows",
            Self::Other => "other",
        }
    }

    pub fn is_wayland(self) -> bool {
        self == Self::Linux(LinuxSessionKind::Wayland)
    }
}

impl Serialize for SessionKind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// Session metadata included in every report.
#[derive(Debug, Clone, Serialize)]
pub struct SessionReport {
    #[serde(rename = "type")]
    pub kind: SessionKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desktop: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compositor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub portal_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wayland_display: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture_backend: Option<String>,
}

/// Full probe output (JSON document root).
#[derive(Debug, Clone, Serialize)]
pub struct ProbeReport {
    pub session: SessionReport,
    pub capabilities: BTreeMap<Capability, CapabilityResult>,
    pub permissions_needed: Vec<String>,
    pub parity_tier: String,
}

/// Options controlling probe behavior.
#[derive(Debug, Clone)]
pub struct ProbeOptions {
    /// Capability keys that must pass for exit code 0.
    pub required: Vec<Capability>,
    /// Poll until required caps pass (seconds); 0 = single run.
    pub wait_permissions_secs: u64,
    /// Print human text to stderr instead of JSON-only stdout.
    pub human: bool,
    /// In-app permissions refresh: never block on a portal picker, start a second hook
    /// thread, open outline/grab (pointer hitch), grab a portal frame, or enumerate
    /// windows (multi-source walk). The panel does not read the skipped results.
    pub in_app: bool,
}

impl Default for ProbeOptions {
    fn default() -> Self {
        Self {
            required: default_required_caps(),
            wait_permissions_secs: 0,
            human: false,
            in_app: false,
        }
    }
}

/// Default capabilities required for macro automation parity.
pub fn default_required_caps() -> Vec<Capability> {
    vec![
        Capability::CaptureOpen,
        Capability::CaptureRect,
        Capability::WindowsList,
        Capability::InputOpen,
        Capability::HotkeysStart,
        Capability::OutlineOpen,
        Capability::GrabOpen,
    ]
}

/// Use the portal token the app saved, so that a screen it may already share
/// is not asked for again. For a probe outside the app, which sets its own.
pub fn use_app_portal_token() -> Result<(), sqyre_persist::PersistError> {
    let data_dir = sqyre_persist::Home::from_env()?.data_dir()?;
    sqyre_capture::set_portal_token_file(data_dir.portal_token_file());
    Ok(())
}

/// Run all capability probes once and return a structured report.
pub fn run_probe(opts: &ProbeOptions) -> ProbeReport {
    let started = Instant::now();
    let session = detect_session();
    session.log_native();

    let mut caps = BTreeMap::new();
    capture::probe_capture(&session, &mut caps, opts);
    window_list::probe_windows(&mut caps, opts);
    input::probe_input(&session, &mut caps);
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    if opts.in_app {
        hotkeys::probe_hotkeys_inferred(&mut caps);
    } else {
        hotkeys::probe_hotkeys(&mut caps);
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    caps.insert(
        Capability::HotkeysStart,
        CapabilityResult::skip("no global key hook on this platform"),
    );
    outline_grab::probe_outline_grab(&mut caps, opts);
    #[cfg(target_os = "linux")]
    linux_portal::probe_portal(&session, &mut caps, opts);
    #[cfg(not(target_os = "linux"))]
    {
        caps.insert(
            Capability::PortalScreencast,
            CapabilityResult::skip("Linux-only"),
        );
        caps.insert(
            Capability::PortalGlobalShortcuts,
            CapabilityResult::skip("Linux-only"),
        );
    }
    permissions::probe_permissions(&session, &mut caps);

    let permissions_needed = permissions::collect_hints(&session, &caps);
    let parity_tier = compute_parity_tier(&caps, &opts.required);

    let elapsed = started.elapsed().as_millis();
    event_log(
        LogType::PermissionChecks,
        "SQYRE_PROBE",
        &[("parity_tier", &parity_tier), ("ms", &elapsed.to_string())],
    );

    ProbeReport {
        session,
        capabilities: caps,
        permissions_needed,
        parity_tier,
    }
}

/// Run probe, optionally waiting for permissions; returns (report, exit_code).
pub fn run_probe_with_wait(opts: &ProbeOptions) -> (ProbeReport, i32) {
    if opts.wait_permissions_secs == 0 {
        let report = run_probe(opts);
        return (report.clone(), exit_code(&report, opts));
    }

    let deadline = WebInstant::now() + Duration::from_secs(opts.wait_permissions_secs.max(1));
    let mut last = run_probe(opts);
    loop {
        let code = exit_code(&last, opts);
        if code == 0 || WebInstant::now() >= deadline {
            return (last, code);
        }
        if opts.human {
            eprintln!(
                "sqyre-probe: waiting for permissions ({}s left)…",
                (deadline - WebInstant::now()).as_secs()
            );
        }
        std::thread::sleep(Duration::from_secs(2));
        last = run_probe(opts);
    }
}

/// Exit code: 0 = all required ok, 1 = capability failure, 2 = internal error.
pub fn exit_code(report: &ProbeReport, opts: &ProbeOptions) -> i32 {
    for key in &opts.required {
        match report.capabilities.get(key) {
            Some(c) if c.status == CapStatus::Ok => {}
            Some(c) if c.status == CapStatus::Skip => {}
            Some(_) | None => return 1,
        }
    }
    0
}

fn compute_parity_tier(
    caps: &BTreeMap<Capability, CapabilityResult>,
    required: &[Capability],
) -> String {
    let mut ok = 0u32;
    let mut need = 0u32;
    for key in required {
        need += 1;
        if matches!(
            caps.get(key).map(|c| &c.status),
            Some(CapStatus::Ok) | Some(CapStatus::Skip)
        ) {
            ok += 1;
        }
    }
    if ok == need {
        "full".into()
    } else if ok > 0 {
        "partial".into()
    } else {
        "none".into()
    }
}

fn detect_session() -> SessionReport {
    #[cfg(target_os = "linux")]
    {
        let info = sqyre_capture::LinuxSessionInfo::detect();
        let portal_version = linux_portal::portal_version();
        SessionReport {
            kind: SessionKind::Linux(info.session_kind),
            desktop: info.desktop.clone(),
            compositor: info.compositor.clone(),
            portal_version,
            display: info.display.clone(),
            wayland_display: info.wayland_display.clone(),
            capture_backend: Some(info.capture_backend().as_str().into()),
        }
    }
    #[cfg(target_os = "windows")]
    {
        SessionReport {
            kind: SessionKind::Windows,
            desktop: None,
            compositor: None,
            portal_version: None,
            display: None,
            wayland_display: None,
            capture_backend: Some("gdi".into()),
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        SessionReport {
            kind: SessionKind::Other,
            desktop: None,
            compositor: None,
            portal_version: None,
            display: None,
            wayland_display: None,
            capture_backend: None,
        }
    }
}

impl SessionReport {
    fn log_native(&self) {
        #[cfg(target_os = "linux")]
        {
            sqyre_capture::LinuxSessionInfo::detect().log_session();
        }
        #[cfg(not(target_os = "linux"))]
        {
            event_log(
                LogType::PermissionChecks,
                "SQYRE_SESSION",
                &[
                    ("type", self.kind.as_str()),
                    (
                        "backend",
                        self.capture_backend.as_deref().unwrap_or("unknown"),
                    ),
                ],
            );
        }
    }
}

pub(crate) fn timed<F: FnOnce() -> CapabilityResult>(f: F) -> CapabilityResult {
    let t0 = Instant::now();
    let mut r = f();
    r.ms = Some(t0.elapsed().as_millis() as u64);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_kind_serializes_to_the_report_strings() {
        for (kind, want) in [
            (SessionKind::Linux(LinuxSessionKind::X11), "\"x11\""),
            (SessionKind::Linux(LinuxSessionKind::Wayland), "\"wayland\""),
            (SessionKind::Linux(LinuxSessionKind::Unknown), "\"unknown\""),
            (SessionKind::Windows, "\"windows\""),
            (SessionKind::Other, "\"other\""),
        ] {
            assert_eq!(serde_json::to_string(&kind).unwrap(), want);
        }
    }

    #[test]
    fn default_required_non_empty() {
        assert!(default_required_caps().len() >= 5);
    }

    #[test]
    fn probe_runs_without_panic() {
        let report = run_probe(&ProbeOptions::default());
        assert!(report.capabilities.contains_key(&Capability::CaptureOpen));
        assert!(!report.parity_tier.is_empty());
    }

    #[test]
    fn exit_code_ok_when_all_required_skip_or_ok() {
        let mut caps = BTreeMap::new();
        caps.insert(Capability::CaptureOpen, CapabilityResult::skip("headless"));
        let report = ProbeReport {
            session: SessionReport {
                kind: SessionKind::Linux(LinuxSessionKind::Unknown),
                desktop: None,
                compositor: None,
                portal_version: None,
                display: None,
                wayland_display: None,
                capture_backend: None,
            },
            capabilities: caps,
            permissions_needed: vec![],
            parity_tier: "partial".into(),
        };
        let opts = ProbeOptions {
            required: vec![Capability::CaptureOpen],
            ..ProbeOptions::default()
        };
        assert_eq!(exit_code(&report, &opts), 0);
    }

    #[test]
    fn exit_code_fail_on_missing_required() {
        let report = ProbeReport {
            session: SessionReport {
                kind: SessionKind::Other,
                desktop: None,
                compositor: None,
                portal_version: None,
                display: None,
                wayland_display: None,
                capture_backend: None,
            },
            capabilities: BTreeMap::new(),
            permissions_needed: vec![],
            parity_tier: "none".into(),
        };
        let opts = ProbeOptions {
            required: vec![Capability::GrabOpen],
            ..ProbeOptions::default()
        };
        assert_eq!(exit_code(&report, &opts), 1);
    }
}
