//! Wayland foreign-toplevel listing (wlr + ext), the window in front (wlr, and
//! COSMIC's addition to ext), and wlr activate.

use super::app_resolve::resolve_app_id;
use crate::window_match::titles_equal;
use crate::AutomationError;
use crate::{window_matches_process, CaptureError, WindowInfo};
use cosmic_protocols::toplevel_info::v1::client::{
    zcosmic_toplevel_handle_v1, zcosmic_toplevel_info_v1,
};
use parking_lot::Mutex;
use sqyre_domain::LogType;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use wayland_client::backend::WaylandError;
use wayland_client::protocol::{wl_output, wl_registry, wl_seat};
use wayland_client::{event_created_child, Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1, ext_foreign_toplevel_list_v1,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1, zwlr_foreign_toplevel_manager_v1,
};

/// One open window, as far as its events have told.
#[derive(Default)]
struct Draft {
    title: String,
    app_id: String,
    activated: bool,
    /// The app's process name and path, kept once read: finding them scans
    /// every running process.
    app: Option<(String, String)>,
}

/// The open windows, kept up to date by the compositor's events.
#[derive(Default)]
struct Windows {
    drafts: HashMap<u32, Draft>,
    /// The compositor marks the window in front. The ext list alone has no
    /// such mark, so there no window looks active.
    marks_active: bool,
}

/// What the compositor says about the window in front.
#[derive(Debug, PartialEq)]
pub(crate) enum Front {
    /// It does not tell.
    Untold,
    /// No window is in front.
    Nothing,
    Window(WindowInfo),
}

impl Windows {
    fn opened(&mut self, id: u32) {
        self.drafts.insert(id, Draft::default());
    }

    fn closed(&mut self, id: u32) {
        self.drafts.remove(&id);
    }

    fn title(&mut self, id: u32, title: String) {
        if let Some(draft) = self.drafts.get_mut(&id) {
            draft.title = title;
        }
    }

    fn app_id(&mut self, id: u32, app_id: String) {
        if let Some(draft) = self.drafts.get_mut(&id) {
            draft.app_id = app_id;
            draft.app = None;
        }
    }

    fn activated(&mut self, id: u32, activated: bool) {
        if let Some(draft) = self.drafts.get_mut(&id) {
            draft.activated = activated;
        }
    }

    /// The window in front, its app read with `resolve` the first time.
    fn front(&mut self, resolve: impl Fn(&str) -> (String, String)) -> Front {
        if !self.marks_active {
            return Front::Untold;
        }
        self.drafts
            .values_mut()
            .find(|d| d.activated && !d.title.trim().is_empty())
            .map_or(Front::Nothing, |d| Front::Window(d.info(resolve)))
    }

    fn list(&mut self) -> Vec<WindowInfo> {
        self.drafts
            .values_mut()
            .filter(|d| !d.title.trim().is_empty())
            .map(|d| {
                let mut info = d.info(resolve_app_id);
                let app_id = d.app_id.trim();
                let key = if app_id.is_empty() {
                    &info.process_path
                } else {
                    app_id
                };
                info.icon = super::app_resolve::desktop_icon_for_app_id(key);
                info
            })
            .collect()
    }
}

impl Draft {
    /// The window without its icon.
    fn info(&mut self, resolve: impl Fn(&str) -> (String, String)) -> WindowInfo {
        let app_id = self.app_id.trim();
        let (mut process_name, mut process_path) = if app_id.is_empty() {
            (String::new(), String::new())
        } else {
            self.app.get_or_insert_with(|| resolve(app_id)).clone()
        };
        // Compositor sometimes leaves app_id empty while the title is the desktop id
        // (e.g. `net.lutris.Lutris`), or `/proc` resolution yields nothing inside Flatpak.
        if process_path.is_empty() {
            let fallback = if !app_id.is_empty() {
                app_id
            } else {
                self.title.trim()
            };
            if !fallback.is_empty() {
                process_path = fallback.to_string();
                if process_name.is_empty() {
                    process_name = fallback.to_string();
                }
            }
        }
        WindowInfo {
            title: self.title.clone(),
            process_name,
            process_path,
            icon: None,
        }
    }
}

#[derive(Default)]
struct State {
    windows: Windows,
    wlr_handles: HashMap<u32, zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1>,
    wlr_mgr: Option<zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1>,
    ext_list: Option<ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1>,
    /// COSMIC tells here which window of the ext list is in front.
    cosmic_info: Option<zcosmic_toplevel_info_v1::ZcosmicToplevelInfoV1>,
    cosmic_handles: HashMap<u32, zcosmic_toplevel_handle_v1::ZcosmicToplevelHandleV1>,
    /// COSMIC has sent the marks of the windows asked for so far.
    cosmic_told: bool,
    seat: Option<wl_seat::WlSeat>,
    /// The compositor sends no more window events.
    finished: bool,
}

/// The first version that adds to the ext list; before it COSMIC kept its own.
const COSMIC_INFO_VERSION: u32 = 2;
/// How long opening waits for COSMIC's marks: mostly 15 ms, near 300 ms on a
/// desktop that is not redrawing, at most 500 ms.
const COSMIC_MARK_WAIT: Duration = Duration::from_millis(5);
const COSMIC_MARK_WAITS: u32 = 100;

/// Cached: compositor has no wlr/ext foreign-toplevel (typical GNOME).
static FOREIGN_TOPLEVEL_MISSING: AtomicBool = AtomicBool::new(false);

/// The one open connection. The compositor pushes changes to it, so a read
/// costs what changed since the last one, and nothing when nothing did. Left
/// unread for long the compositor may drop it; the next read opens another.
static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

struct Watch {
    conn: Connection,
    queue: EventQueue<State>,
    state: State,
}

pub(crate) fn list_windows() -> Result<Vec<WindowInfo>, CaptureError> {
    with_watch(|watch| Ok(watch.state.windows.list()))
}

/// The window in front, without its icon.
pub(crate) fn front() -> Result<Front, CaptureError> {
    with_watch(|watch| Ok(watch.state.windows.front(resolve_app_id)))
}

pub(crate) fn activate(process_path: &str, window_title: &str) -> Result<bool, AutomationError> {
    with_watch(|watch| watch.activate(process_path, window_title))
        .map_err(|e| AutomationError::Message(e.to_string()))
}

/// Run `read` on the open windows as they are now. A connection that broke is
/// opened again, and one `read` fails on is not kept.
fn with_watch<T>(
    read: impl FnOnce(&mut Watch) -> Result<T, CaptureError>,
) -> Result<T, CaptureError> {
    if FOREIGN_TOPLEVEL_MISSING.load(Ordering::Relaxed) {
        return Err(missing());
    }
    let mut slot = WATCH.lock();
    let kept = slot
        .take()
        .and_then(|mut watch| watch.catch_up().is_ok().then_some(watch));
    let mut watch = match kept {
        Some(watch) => watch,
        None => Watch::open()?,
    };
    let out = read(&mut watch)?;
    *slot = Some(watch);
    Ok(out)
}

fn missing() -> CaptureError {
    CaptureError::Message("compositor does not advertise foreign-toplevel".into())
}

fn wayland_err(op: &'static str, e: impl std::fmt::Display) -> CaptureError {
    CaptureError::Wayland {
        op,
        detail: e.to_string(),
    }
}

impl Watch {
    fn open() -> Result<Self, CaptureError> {
        let conn = Connection::connect_to_env().map_err(|e| wayland_err("connect", e))?;
        let mut queue = conn.new_event_queue();
        let _registry = conn.display().get_registry(&queue.handle(), ());
        let mut state = State::default();
        queue
            .roundtrip(&mut state)
            .map_err(|e| wayland_err("registry roundtrip", e))?;
        if state.wlr_mgr.is_none() && state.ext_list.is_none() {
            FOREIGN_TOPLEVEL_MISSING.store(true, Ordering::Relaxed);
            return Err(missing());
        }
        for _ in 0..4 {
            queue
                .roundtrip(&mut state)
                .map_err(|e| wayland_err("toplevel roundtrip", e))?;
        }
        // COSMIC sends the marks on its next cycle, after the round trips; the
        // first read would otherwise see no window in front.
        for _ in 0..COSMIC_MARK_WAITS {
            if state.cosmic_told || state.cosmic_handles.is_empty() {
                break;
            }
            std::thread::sleep(COSMIC_MARK_WAIT);
            queue
                .roundtrip(&mut state)
                .map_err(|e| wayland_err("toplevel roundtrip", e))?;
        }
        sqyre_ports::diag::note(
            LogType::OpenWindows,
            &format!(
                "wayland: following open windows, active window told={}",
                state.windows.marks_active
            ),
        );
        Ok(Self { conn, queue, state })
    }

    /// Take in what the compositor sent since the last read, without waiting.
    fn catch_up(&mut self) -> Result<(), CaptureError> {
        let failed = |e: &dyn std::fmt::Display| wayland_err("toplevel read", e);
        self.queue.flush().map_err(|e| failed(&e))?;
        loop {
            self.queue
                .dispatch_pending(&mut self.state)
                .map_err(|e| failed(&e))?;
            // Nothing to read is no events from libwayland, which the app links,
            // and `WouldBlock` from the Rust backend.
            let read = match self.queue.prepare_read() {
                Some(guard) => guard.read(),
                None => self.conn.backend().dispatch_inner_queue(),
            };
            match read {
                Ok(0) => break,
                Ok(_) => {}
                Err(WaylandError::Io(e)) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => return Err(failed(&e)),
            }
        }
        if self.state.finished {
            return Err(failed(&"the compositor ended the window list"));
        }
        Ok(())
    }

    fn activate(&mut self, process_path: &str, window_title: &str) -> Result<bool, CaptureError> {
        let Some(seat) = self.state.seat.clone() else {
            return Ok(false);
        };
        let State {
            windows,
            wlr_handles,
            ..
        } = &mut self.state;
        let target = windows.drafts.iter_mut().find_map(|(id, draft)| {
            let handle = wlr_handles.get(id)?;
            if !titles_equal(&draft.title, window_title) {
                return None;
            }
            let info = draft.info(resolve_app_id);
            let ours = window_matches_process(&info, process_path) || info.process_path.is_empty();
            ours.then_some(handle)
        });
        let Some(handle) = target else {
            return Ok(false);
        };
        handle.activate(&seat);
        let _ = self.conn.flush();
        self.queue
            .roundtrip(&mut self.state)
            .map_err(|e| wayland_err("activate roundtrip", e))?;
        Ok(true)
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        else {
            return;
        };
        if interface
            == zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1::interface().name
            && state.wlr_mgr.is_none()
        {
            let mgr = registry
                .bind::<zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1, _, _>(
                    name,
                    version.min(2),
                    qh,
                    (),
                );
            state.wlr_mgr = Some(mgr);
            state.windows.marks_active = true;
        } else if interface
            == ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1::interface().name
            && state.ext_list.is_none()
        {
            let list = registry
                .bind::<ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1, _, _>(
                    name,
                    version.min(1),
                    qh,
                    (),
                );
            state.ext_list = Some(list);
        } else if interface == zcosmic_toplevel_info_v1::ZcosmicToplevelInfoV1::interface().name
            && version >= COSMIC_INFO_VERSION
            && state.cosmic_info.is_none()
        {
            let info = registry.bind::<zcosmic_toplevel_info_v1::ZcosmicToplevelInfoV1, _, _>(
                name,
                COSMIC_INFO_VERSION,
                qh,
                (),
            );
            state.cosmic_info = Some(info);
            state.windows.marks_active = true;
        } else if interface == wl_seat::WlSeat::interface().name && state.seat.is_none() {
            state.seat = Some(registry.bind::<wl_seat::WlSeat, _, _>(name, version.min(1), qh, ()));
        }
    }
}

impl Dispatch<zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } => {
                let id = toplevel.id().protocol_id();
                state.windows.opened(id);
                state.wlr_handles.insert(id, toplevel);
            }
            zwlr_foreign_toplevel_manager_v1::Event::Finished => state.finished = true,
            _ => {}
        }
    }

    event_created_child!(State, zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1, ())
    ]);
}

impl Dispatch<zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        handle: &zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let id = handle.id().protocol_id();
        match event {
            zwlr_foreign_toplevel_handle_v1::Event::Title { title } => {
                state.windows.title(id, title);
            }
            zwlr_foreign_toplevel_handle_v1::Event::AppId { app_id } => {
                state.windows.app_id(id, app_id);
            }
            zwlr_foreign_toplevel_handle_v1::Event::State { state: bytes } => {
                state.windows.activated(id, has_activated(&bytes));
            }
            zwlr_foreign_toplevel_handle_v1::Event::Closed => {
                state.windows.closed(id);
                state.wlr_handles.remove(&id);
                handle.destroy();
            }
            _ => {}
        }
    }

    event_created_child!(State, zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1, [
        zwlr_foreign_toplevel_handle_v1::EVT_OUTPUT_ENTER_OPCODE => (wl_output::WlOutput, ())
    ]);
}

impl Dispatch<ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } => {
                let id = toplevel.id().protocol_id();
                state.windows.opened(id);
                if let Some(info) = &state.cosmic_info {
                    let handle = info.get_cosmic_toplevel(&toplevel, qh, id);
                    state.cosmic_handles.insert(id, handle);
                }
            }
            ext_foreign_toplevel_list_v1::Event::Finished => state.finished = true,
            _ => {}
        }
    }

    event_created_child!(State, ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1, ())
    ]);
}

impl Dispatch<ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        handle: &ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let id = handle.id().protocol_id();
        match event {
            ext_foreign_toplevel_handle_v1::Event::Title { title } => {
                state.windows.title(id, title);
            }
            ext_foreign_toplevel_handle_v1::Event::AppId { app_id } => {
                state.windows.app_id(id, app_id);
            }
            ext_foreign_toplevel_handle_v1::Event::Closed => {
                state.windows.closed(id);
                if let Some(cosmic) = state.cosmic_handles.remove(&id) {
                    cosmic.destroy();
                }
                handle.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<zcosmic_toplevel_info_v1::ZcosmicToplevelInfoV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &zcosmic_toplevel_info_v1::ZcosmicToplevelInfoV1,
        event: zcosmic_toplevel_info_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zcosmic_toplevel_info_v1::Event::Done = event {
            state.cosmic_told = true;
        }
    }

    event_created_child!(State, zcosmic_toplevel_info_v1::ZcosmicToplevelInfoV1, [
        zcosmic_toplevel_info_v1::EVT_TOPLEVEL_OPCODE => (zcosmic_toplevel_handle_v1::ZcosmicToplevelHandleV1, 0)
    ]);
}

/// Carries the id of the ext window it adds to.
impl Dispatch<zcosmic_toplevel_handle_v1::ZcosmicToplevelHandleV1, u32> for State {
    fn event(
        state: &mut Self,
        _: &zcosmic_toplevel_handle_v1::ZcosmicToplevelHandleV1,
        event: zcosmic_toplevel_handle_v1::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zcosmic_toplevel_handle_v1::Event::State { state: bytes } = event {
            state.windows.activated(*id, has_activated(&bytes));
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_seat::WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_output::WlOutput,
        _: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// The activated state, the same number in the wlr and COSMIC protocols.
const ACTIVATED: u32 = 2;

fn has_activated(bytes: &[u8]) -> bool {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .any(|c| u32::from_le_bytes(*c) == ACTIVATED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Farm (id 1) and Fish (id 2) are open, Farm in front.
    fn farm_and_fish(marks_active: bool) -> Windows {
        let mut windows = Windows {
            marks_active,
            ..Windows::default()
        };
        for (id, app) in [(1, "Farm"), (2, "Fish")] {
            windows.opened(id);
            windows.title(id, app.into());
            windows.app_id(id, format!("org.{app}"));
        }
        windows.activated(1, true);
        windows
    }

    fn path_of(front: Front) -> String {
        match front {
            Front::Window(window) => window.process_path,
            other => panic!("no window in front: {other:?}"),
        }
    }

    #[test]
    fn only_the_window_in_front_has_its_app_read_and_only_once() {
        let reads = Cell::new(0);
        let resolve = |app_id: &str| {
            reads.set(reads.get() + 1);
            (String::new(), format!("/bin/{app_id}"))
        };
        let mut windows = farm_and_fish(true);
        for _ in 0..3 {
            assert_eq!(path_of(windows.front(resolve)), "/bin/org.Farm");
        }
        windows.title(1, "Farm - Level 2".into());
        assert_eq!(path_of(windows.front(resolve)), "/bin/org.Farm");
        assert_eq!(reads.get(), 1, "a new title keeps the app");

        windows.activated(1, false);
        windows.activated(2, true);
        assert_eq!(path_of(windows.front(resolve)), "/bin/org.Fish");
        assert_eq!(reads.get(), 2);

        windows.app_id(2, "org.Shark".into());
        assert_eq!(path_of(windows.front(resolve)), "/bin/org.Shark");
        assert_eq!(reads.get(), 3, "a new app id is read again");

        windows.closed(2);
        assert_eq!(windows.front(resolve), Front::Nothing);
        assert_eq!(reads.get(), 3);
    }

    /// A watch on a compositor that is `socket`'s other end.
    fn watch_on(socket: std::os::unix::net::UnixStream) -> Watch {
        let conn = Connection::from_socket(socket).expect("wrap the socket");
        Watch {
            queue: conn.new_event_queue(),
            conn,
            state: State::default(),
        }
    }

    #[test]
    fn catching_up_ends_when_the_compositor_has_sent_nothing() {
        let (ours, compositor) = std::os::unix::net::UnixStream::pair().expect("socket pair");
        let mut watch = watch_on(ours);
        let (done, ended) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let quiet = watch.catch_up().is_ok();
            drop(compositor);
            let gone = watch.catch_up().is_err();
            done.send((quiet, gone)).expect("the test waits");
        });
        let ends = ended.recv_timeout(Duration::from_secs(10));
        assert_eq!(ends, Ok((true, true)), "quiet is fine, gone is an error");
    }

    #[test]
    fn wlr_and_cosmic_mark_the_window_in_front_alike() {
        let wlr = zwlr_foreign_toplevel_handle_v1::State::Activated;
        let cosmic = zcosmic_toplevel_handle_v1::State::Activated;
        assert_eq!((u32::from(wlr), u32::from(cosmic)), (ACTIVATED, ACTIVATED));

        let bytes =
            |states: &[u32]| -> Vec<u8> { states.iter().flat_map(|s| s.to_le_bytes()).collect() };
        assert!(
            has_activated(&bytes(&[0, ACTIVATED])),
            "maximized, in front"
        );
        assert!(!has_activated(&bytes(&[0, 3])), "maximized, fullscreen");
        assert!(!has_activated(&[]));
    }

    #[test]
    fn a_list_without_active_marks_reads_no_app_to_say_so() {
        let mut windows = farm_and_fish(false);
        let front = windows.front(|_| panic!("read an app it cannot use"));
        assert_eq!(front, Front::Untold);
    }
}
