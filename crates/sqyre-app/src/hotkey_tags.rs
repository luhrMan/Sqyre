//! Which macros' hotkeys are armed (`global-keys.md`, Hotkey tags).

use sqyre_bridges::{Chord, ChordBinding};
use sqyre_domain::TagName;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_overlay::focus_gate::{button_is_focus_gated, focus_identity_key, program_owns_focus};
use sqyre_persist::{Library, Settings};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_ports::WindowInfo;

use crate::core::Core;

/// Whose tags the hotkeys follow while that is on. The tags themselves are
/// the library data's, for the macro list shows them.
#[derive(Default)]
pub(crate) struct HotkeyTags {
    /// The program window in front.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    followed_window: Option<WindowInfo>,
}

/// Whether `filter` picks a macro tagged `tags`: a tag picks itself and
/// the tags under it, and the blank tag picks untagged macros.
fn picks(filter: &TagName, tags: &[TagName]) -> bool {
    if filter.key().is_empty() {
        tags.iter().all(|tag| tag.key().is_empty())
    } else {
        tags.iter().any(|tag| tag.key().is_under(filter.key()))
    }
}

/// Whether `filter` picks any macro of `library`.
pub(crate) fn picks_any(library: &Library, filter: &TagName) -> bool {
    let mut macros = library.macros().iter();
    macros.any(|(_, macro_)| picks(filter, &macro_.meta.tags))
}

/// The tags whose macros' hotkeys the settings arm.
pub(crate) fn saved_hotkey_tags(settings: &Settings) -> Vec<TagName> {
    let saved = &settings.runtime.hotkey_tag_filters;
    saved.iter().map(TagName::new).collect()
}

/// Arm the hotkeys of the macros the chosen tags pick, all of them
/// when no tag is chosen, but for those turned off, and keep the choice in the settings.
pub(crate) fn bind_hotkeys(core: &mut Core) {
    let filters = core.library.armed_tags();
    let bindings: Vec<ChordBinding> = core
        .library
        .handle
        .library()
        .macros()
        .entries()
        .filter(|(_, _, macro_)| !macro_.meta.hotkey_off)
        .filter(|(_, _, macro_)| {
            filters.is_empty() || filters.iter().any(|f| picks(f, &macro_.meta.tags))
        })
        .filter_map(|(_, name, macro_)| {
            let chord = Chord::new(&macro_.meta.hotkey);
            (!chord.is_empty()).then(|| ChordBinding {
                macro_: name.clone(),
                chord,
                trigger: macro_.meta.hotkey_trigger,
            })
        })
        .collect();
    let chosen = &core.library.live_filters;
    core.settings.value.runtime.hotkey_tag_filters =
        chosen.iter().map(|f| f.as_str().to_string()).collect();
    core.platform.bridges.chords.set_bindings(bindings);
}

/// Forget chosen tags no macro has any more: with no group left to
/// turn them off, they would keep every other hotkey off. A macro
/// that does not load hides its tags, so then nothing is forgotten.
fn drop_dead_tags(core: &mut Core) {
    let handle = &core.library.handle;
    let library = handle.library();
    if handle.load_error().is_some() || !library.broken_macros().is_empty() {
        return;
    }
    core.library
        .live_filters
        .retain(|filter| picks_any(library, filter));
}

impl HotkeyTags {
    /// Follow a library change: the tags that are gone, and those of the
    /// followed program.
    pub(crate) fn refresh(&self, core: &mut Core) {
        drop_dead_tags(core);
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        self.derive_followed_tags(core);
    }

    /// Follow `window`, the program in front. With none to name, the last
    /// one stands while the setting is on. Whether it has other tags.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn follow(&mut self, core: &mut Core, window: Option<WindowInfo>) -> bool {
        let on = core.settings.value.runtime.hotkey_tags_while_focused;
        let key = |window: &Option<WindowInfo>| window.as_ref().map(focus_identity_key);
        let same = key(&self.followed_window) == key(&window);
        if (on && (window.is_none() || same)) || (!on && self.followed_window.is_none()) {
            return false;
        }
        self.followed_window = window.filter(|_| on);
        let before = core.library.followed_tags.take();
        self.derive_followed_tags(core);
        let others = core.library.followed_tags != before;
        if others {
            let tags = &core.library.followed_tags;
            sqyre_ports::diag::note(
                sqyre_domain::LogType::Hotkeys,
                &format!("hotkey tags: following {before:?} -> {tags:?}"),
            );
        }
        others
    }

    /// The followed program's name and tags, those that pick a macro:
    /// none for a window that is no program's.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn derive_followed_tags(&self, core: &mut Core) {
        let library = core.library.handle.library();
        let tags = self.followed_window.as_ref().map(|window| {
            let mut owners: Vec<_> = library
                .programs()
                .iter()
                .filter(|(name, _)| button_is_focus_gated(name.as_str()))
                .map(|(name, program)| (name, program, crate::overlay::window_binding(program)))
                .filter(|(name, _, binding)| {
                    program_owns_focus(binding.as_ref(), name.as_str(), Some(window))
                })
                .collect();
            // A program bound to the window comes before one that only
            // sounds like it.
            owners.sort_by_key(|(_, _, binding)| binding.is_none());
            let owner = owners.first();
            let tags = owner.into_iter().flat_map(|(name, program, _)| {
                std::iter::once(TagName::new(name.as_str())).chain(program.meta.tags.clone())
            });
            tags.filter(|tag| !tag.key().is_empty() && picks_any(library, tag))
                .collect()
        });
        core.library.followed_tags = tags;
    }
}

#[cfg(test)]
mod tests;
