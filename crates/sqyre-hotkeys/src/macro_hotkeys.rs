//! Per-macro chord register / match / fire.

use parking_lot::Mutex;
use sqyre_domain::Key;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

/// How a macro chord fires once the keys are held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum HotkeyTrigger {
    #[default]
    Press,
    Release,
}

impl HotkeyTrigger {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "release" => Self::Release,
            _ => Self::Press,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Press => "press",
            Self::Release => "release",
        }
    }

    pub fn ui_label(self) -> &'static str {
        match self {
            Self::Press => "On press",
            Self::Release => "On release",
        }
    }

    pub fn from_ui_label(s: &str) -> Self {
        if s.eq_ignore_ascii_case("On release") || s.eq_ignore_ascii_case("release") {
            Self::Release
        } else {
            Self::Press
        }
    }
}

impl std::fmt::Display for HotkeyTrigger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&str> for HotkeyTrigger {
    fn from(s: &str) -> Self {
        Self::parse(s)
    }
}

impl From<String> for HotkeyTrigger {
    fn from(s: String) -> Self {
        Self::parse(&s)
    }
}

/// One registered macro chord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacroHotkeyBinding {
    pub macro_name: String,
    pub chord: Vec<Key>,
    pub trigger: HotkeyTrigger,
}

impl MacroHotkeyBinding {
    pub fn new(macro_name: impl Into<String>, chord: Vec<Key>, trigger: HotkeyTrigger) -> Self {
        Self {
            macro_name: macro_name.into(),
            chord: normalize_chord(&chord),
            trigger,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.chord.is_empty()
    }
}

/// Display `"ctrl + shift + a"`.
pub fn format_hotkey(chord: &[Key]) -> String {
    sqyre_domain::join_keys(chord, " + ")
}

fn normalize_chord(keys: &[Key]) -> Vec<Key> {
    let mut out = keys.to_vec();
    // Stable order for display/compare; match does not require order.
    out.sort();
    out.dedup();
    // Linux egui formerly mapped `modifiers.command` → `cmd` while it is actually
    // Ctrl, so recorded chords often contain both `cmd` and `ctrl` for Ctrl-only
    // shortcuts. Drop the spurious `cmd` so focused and unfocused (evdev) agree.
    #[cfg(target_os = "linux")]
    if out.iter().any(|k| matches!(k, Key::Ctrl | Key::RCtrl)) && out.contains(&Key::Cmd) {
        out.retain(|k| *k != Key::Cmd);
    }
    out
}

/// Whether every chord key is held (a modifier on either side counts).
pub fn chord_all_pressed(pressed: &HashSet<Key>, chord: &[Key]) -> bool {
    !chord.is_empty() && chord.iter().all(|k| k.held_in(pressed))
}

/// Whether no chord key (on either side, for a modifier) remains held.
pub fn chord_fully_released(pressed: &HashSet<Key>, chord: &[Key]) -> bool {
    chord.iter().all(|k| !k.held_in(pressed))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReleasePhase {
    Idle,
    WaitingLeave,
    WaitingFullRelease,
}

struct BindingRuntime {
    binding: MacroHotkeyBinding,
    latched: bool,
    release: ReleasePhase,
}

/// Edge reported by a compositor-owned shortcut.
#[cfg(all(feature = "portal-shortcuts", target_os = "linux"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShortcutEdge {
    Activated,
    Deactivated,
}

struct Inner {
    bindings: Mutex<Vec<BindingRuntime>>,
    suspend_count: Mutex<u32>,
    pressed: Mutex<HashSet<Key>>,
    /// Macros whose chords the desktop delivers (GlobalShortcuts portal); key
    /// matching skips them so they do not fire twice.
    system_owned: Mutex<HashSet<String>>,
}

/// Shared registry between the hook thread and the UI.
#[derive(Clone)]
pub struct MacroHotkeyBridge {
    inner: Arc<Inner>,
}

impl MacroHotkeyBridge {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                bindings: Mutex::new(Vec::new()),
                suspend_count: Mutex::new(0),
                pressed: Mutex::new(HashSet::new()),
                system_owned: Mutex::new(HashSet::new()),
            }),
        }
    }

    #[cfg(all(feature = "portal-shortcuts", target_os = "linux"))]
    pub(crate) fn set_system_owned(&self, names: HashSet<String>) {
        *self.inner.system_owned.lock() = names;
    }

    /// Fire a compositor-delivered shortcut, honoring suspend and the binding trigger.
    #[cfg(all(feature = "portal-shortcuts", target_os = "linux"))]
    pub(crate) fn on_system_shortcut(
        &self,
        macro_name: &str,
        edge: ShortcutEdge,
        on_fire: &dyn Fn(String),
    ) {
        if self.is_suspended() || !self.inner.system_owned.lock().contains(macro_name) {
            return;
        }
        let trigger = self
            .inner
            .bindings
            .lock()
            .iter()
            .find(|r| r.binding.macro_name == macro_name)
            .map(|r| r.binding.trigger);
        let fire = matches!(
            (trigger, edge),
            (Some(HotkeyTrigger::Press), ShortcutEdge::Activated)
                | (Some(HotkeyTrigger::Release), ShortcutEdge::Deactivated)
        );
        if fire {
            on_fire(macro_name.to_string());
        }
    }

    /// Replace all bindings (skip empty chords). Resets per-chord fire state.
    pub fn set_bindings(&self, bindings: Vec<MacroHotkeyBinding>) {
        let runtimes = bindings
            .into_iter()
            .filter(|b| !b.is_empty())
            .map(|binding| BindingRuntime {
                binding,
                latched: false,
                release: ReleasePhase::Idle,
            })
            .collect();
        *self.inner.bindings.lock() = runtimes;
    }

    pub fn bindings(&self) -> Vec<MacroHotkeyBinding> {
        self.inner
            .bindings
            .lock()
            .iter()
            .map(|r| r.binding.clone())
            .collect()
    }

    /// Run `f` while no chord evaluation is firing, so a shared chord's macros are
    /// observed all-or-nothing. `f` must not call back into this bridge.
    pub fn between_fires<R>(&self, f: impl FnOnce() -> R) -> R {
        let _bindings = self.inner.bindings.lock();
        f()
    }

    /// Refcounted: while >0, chords do not fire.
    pub fn suspend(&self) {
        *self.inner.suspend_count.lock() += 1;
        self.reset_fire_state();
    }

    pub fn resume(&self) {
        let mut c = self.inner.suspend_count.lock();
        if *c > 0 {
            *c -= 1;
        }
        if *c == 0 {
            self.reset_fire_state();
        }
    }

    pub fn is_suspended(&self) -> bool {
        *self.inner.suspend_count.lock() > 0
    }

    fn reset_fire_state(&self) {
        for r in self.inner.bindings.lock().iter_mut() {
            r.latched = false;
            r.release = ReleasePhase::Idle;
        }
    }

    /// Snapshot of currently pressed keys, in [`Key`] order (for record UI).
    pub fn pressed_keys(&self) -> Vec<Key> {
        let mut v: Vec<Key> = self.inner.pressed.lock().iter().copied().collect();
        v.sort();
        v
    }

    /// Hotkey thread: mirror pressed set + evaluate chords.
    pub fn on_pressed_keys(&self, pressed: &HashSet<Key>, on_fire: &dyn Fn(String)) {
        // Reuse the existing HashSet allocation; match against the caller's set.
        self.inner.pressed.lock().clone_from(pressed);
        if *self.inner.suspend_count.lock() > 0 {
            return;
        }

        let system_owned = self.inner.system_owned.lock();
        let mut bindings = self.inner.bindings.lock();
        for runtime in bindings.iter_mut() {
            if system_owned.contains(&runtime.binding.macro_name) {
                continue;
            }
            let all = chord_all_pressed(pressed, &runtime.binding.chord);
            let released = chord_fully_released(pressed, &runtime.binding.chord);
            match runtime.binding.trigger {
                HotkeyTrigger::Press => {
                    if all {
                        if !runtime.latched {
                            runtime.latched = true;
                            on_fire(runtime.binding.macro_name.clone());
                        }
                    } else if runtime.latched {
                        runtime.latched = false;
                    }
                }
                HotkeyTrigger::Release => match runtime.release {
                    ReleasePhase::Idle => {
                        if all {
                            runtime.release = ReleasePhase::WaitingLeave;
                        }
                    }
                    ReleasePhase::WaitingLeave => {
                        if !all {
                            runtime.release = ReleasePhase::WaitingFullRelease;
                        }
                    }
                    ReleasePhase::WaitingFullRelease => {
                        if released {
                            runtime.release = ReleasePhase::Idle;
                            on_fire(runtime.binding.macro_name.clone());
                        } else if all {
                            // Chord re-held before full release — restart wait.
                            runtime.release = ReleasePhase::WaitingLeave;
                        }
                    }
                },
            }
        }
    }

    /// Block until `chord` is fully released (used after recording).
    pub fn wait_until_released(&self, chord: &[Key], poll: Duration) {
        let chord = normalize_chord(chord);
        if chord.is_empty() {
            return;
        }
        loop {
            {
                let pressed = self.inner.pressed.lock();
                if chord_fully_released(&pressed, &chord) {
                    return;
                }
            }
            std::thread::sleep(poll);
        }
    }
}

impl Default for MacroHotkeyBridge {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn binding_sorts_and_formats_its_chord() {
        let b = MacroHotkeyBinding::new(
            "m",
            vec![Key::Shift, Key::Ctrl, Key::A, Key::Ctrl],
            HotkeyTrigger::Press,
        );
        assert_eq!(b.chord, vec![Key::Ctrl, Key::Shift, Key::A]);
        assert_eq!(format_hotkey(&b.chord), "ctrl + shift + a");
        assert_eq!(format_hotkey(&[]), "");
    }

    #[test]
    fn linux_strips_spurious_cmd_when_ctrl_present() {
        let b = MacroHotkeyBinding::new(
            "m",
            vec![Key::Cmd, Key::Ctrl, Key::D2],
            HotkeyTrigger::Press,
        );
        #[cfg(target_os = "linux")]
        assert_eq!(b.chord, vec![Key::Ctrl, Key::D2]);
        #[cfg(not(target_os = "linux"))]
        assert_eq!(b.chord, vec![Key::Ctrl, Key::Cmd, Key::D2]);
    }

    #[test]
    fn trigger_parse_and_labels() {
        assert_eq!(HotkeyTrigger::parse("release"), HotkeyTrigger::Release);
        assert_eq!(HotkeyTrigger::parse(""), HotkeyTrigger::Press);
        assert_eq!(
            HotkeyTrigger::from_ui_label("On release"),
            HotkeyTrigger::Release
        );
        assert_eq!(HotkeyTrigger::Press.ui_label(), "On press");
    }

    #[test]
    fn press_fires_once_until_release() {
        let bridge = MacroHotkeyBridge::new();
        bridge.set_bindings(vec![MacroHotkeyBinding::new(
            "M",
            vec![sqyre_domain::Key::Ctrl, sqyre_domain::Key::A],
            HotkeyTrigger::Press,
        )]);
        let fires = AtomicUsize::new(0);
        let fire = |_: String| {
            fires.fetch_add(1, Ordering::SeqCst);
        };

        let mut pressed = HashSet::new();
        pressed.insert(sqyre_domain::Key::Ctrl);
        pressed.insert(sqyre_domain::Key::A);
        bridge.on_pressed_keys(&pressed, &fire);
        bridge.on_pressed_keys(&pressed, &fire); // repeat / latch
        assert_eq!(fires.load(Ordering::SeqCst), 1);

        pressed.remove(&sqyre_domain::Key::A);
        bridge.on_pressed_keys(&pressed, &fire);
        pressed.insert(sqyre_domain::Key::A);
        bridge.on_pressed_keys(&pressed, &fire);
        assert_eq!(fires.load(Ordering::SeqCst), 2);
    }

    /// Either Ctrl key satisfies a chord saved with `ctrl`; a chord saved with
    /// `rctrl` is satisfied by the same two keys (`held_in` is symmetric).
    #[test]
    fn ctrl_chord_fires_from_either_ctrl_key() {
        for (saved, held) in [
            (sqyre_domain::Key::Ctrl, sqyre_domain::Key::RCtrl),
            (sqyre_domain::Key::Ctrl, sqyre_domain::Key::Ctrl),
            (sqyre_domain::Key::RCtrl, sqyre_domain::Key::RCtrl),
            (sqyre_domain::Key::RCtrl, sqyre_domain::Key::Ctrl),
        ] {
            let bridge = MacroHotkeyBridge::new();
            bridge.set_bindings(vec![MacroHotkeyBinding::new(
                "M",
                vec![saved, sqyre_domain::Key::A],
                HotkeyTrigger::Press,
            )]);
            let fires = AtomicUsize::new(0);
            let pressed = HashSet::from([held, sqyre_domain::Key::A]);
            bridge.on_pressed_keys(&pressed, &|_| {
                fires.fetch_add(1, Ordering::SeqCst);
            });
            assert_eq!(
                fires.load(Ordering::SeqCst),
                1,
                "{saved} saved, {held} held"
            );
        }
    }

    #[test]
    fn release_fires_after_full_release() {
        let bridge = MacroHotkeyBridge::new();
        bridge.set_bindings(vec![MacroHotkeyBinding::new(
            "M",
            vec![sqyre_domain::Key::Ctrl, sqyre_domain::Key::B],
            HotkeyTrigger::Release,
        )]);
        let fires = AtomicUsize::new(0);
        let fire = |name: String| {
            assert_eq!(name, "M");
            fires.fetch_add(1, Ordering::SeqCst);
        };

        let mut pressed = HashSet::new();
        pressed.insert(sqyre_domain::Key::Ctrl);
        pressed.insert(sqyre_domain::Key::B);
        bridge.on_pressed_keys(&pressed, &fire);
        assert_eq!(fires.load(Ordering::SeqCst), 0);

        pressed.remove(&sqyre_domain::Key::B);
        bridge.on_pressed_keys(&pressed, &fire);
        assert_eq!(fires.load(Ordering::SeqCst), 0);

        pressed.remove(&sqyre_domain::Key::Ctrl);
        bridge.on_pressed_keys(&pressed, &fire);
        assert_eq!(fires.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn suspend_blocks_fire() {
        let bridge = MacroHotkeyBridge::new();
        bridge.set_bindings(vec![MacroHotkeyBinding::new(
            "M",
            vec![sqyre_domain::Key::F9],
            HotkeyTrigger::Press,
        )]);
        let fires = AtomicUsize::new(0);
        let fire = |_: String| {
            fires.fetch_add(1, Ordering::SeqCst);
        };
        bridge.suspend();
        let mut pressed = HashSet::new();
        pressed.insert(sqyre_domain::Key::F9);
        bridge.on_pressed_keys(&pressed, &fire);
        assert_eq!(fires.load(Ordering::SeqCst), 0);
        bridge.resume();
        pressed.clear();
        bridge.on_pressed_keys(&pressed, &fire);
        pressed.insert(sqyre_domain::Key::F9);
        bridge.on_pressed_keys(&pressed, &fire);
        assert_eq!(fires.load(Ordering::SeqCst), 1);
    }

    #[cfg(all(feature = "portal-shortcuts", target_os = "linux"))]
    #[test]
    fn system_owned_chords_fire_only_from_portal() {
        let bridge = MacroHotkeyBridge::new();
        bridge.set_bindings(vec![
            MacroHotkeyBinding::new("P", vec![sqyre_domain::Key::F8], HotkeyTrigger::Press),
            MacroHotkeyBinding::new("R", vec![sqyre_domain::Key::F9], HotkeyTrigger::Release),
        ]);
        bridge.set_system_owned(["P".to_string(), "R".to_string()].into());
        let fired = Mutex::new(Vec::new());
        let fire = |name: String| fired.lock().push(name);

        let pressed: HashSet<Key> = [Key::F8, Key::F9].into();
        bridge.on_pressed_keys(&pressed, &fire);
        assert!(fired.lock().is_empty());

        bridge.on_system_shortcut("P", ShortcutEdge::Activated, &fire);
        bridge.on_system_shortcut("P", ShortcutEdge::Deactivated, &fire);
        bridge.on_system_shortcut("R", ShortcutEdge::Activated, &fire);
        bridge.on_system_shortcut("R", ShortcutEdge::Deactivated, &fire);
        assert_eq!(*fired.lock(), vec!["P".to_string(), "R".to_string()]);

        bridge.suspend();
        bridge.on_system_shortcut("P", ShortcutEdge::Activated, &fire);
        assert_eq!(fired.lock().len(), 2);
    }

    #[test]
    fn shift_alias_matches_rshift() {
        let mut pressed = HashSet::new();
        pressed.insert(sqyre_domain::Key::RShift);
        pressed.insert(sqyre_domain::Key::A);
        assert!(chord_all_pressed(
            &pressed,
            &[sqyre_domain::Key::Shift, sqyre_domain::Key::A]
        ));
    }

    #[test]
    fn backspace_and_delete_are_distinct() {
        let mut pressed = HashSet::new();
        pressed.insert(sqyre_domain::Key::Backspace);
        assert!(chord_all_pressed(&pressed, &[sqyre_domain::Key::Backspace]));
        assert!(!chord_all_pressed(&pressed, &[sqyre_domain::Key::Delete]));
        pressed.clear();
        pressed.insert(sqyre_domain::Key::Delete);
        assert!(chord_all_pressed(&pressed, &[sqyre_domain::Key::Delete]));
        assert!(!chord_all_pressed(
            &pressed,
            &[sqyre_domain::Key::Backspace]
        ));
    }
}
