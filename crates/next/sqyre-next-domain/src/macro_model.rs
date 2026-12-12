//! Macro aggregate.

use crate::RunMacro;
use crate::{
    kind, root_loop, Action, ActionKind, EntityName, Key, NameKey, TagName, VarName, VariableDecl,
    VariableStore,
};
use serde::{Deserialize, Serialize};

pub const DEFAULT_KEYBOARD_DELAY: i32 = 25;
pub const DEFAULT_MOUSE_DELAY: i32 = 25;

crate::string_enum! {
    /// How a macro chord fires once the keys are held.
    #[derive(Default, PartialOrd, Ord, Hash)]
    pub enum HotkeyTrigger {
        #[default]
        Press = "press" => "On press",
        Release = "release" => "On release",
    }
}

/// A macro: its root loop of actions, and how and when it runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct Macro {
    /// The macro's name.
    #[field(kind = Text)]
    pub name: EntityName<kind::Macro>,
    /// The loop every action of the macro sits in.
    pub root: Action,
    /// The pause after every action, in milliseconds.
    #[serde(rename = "globaldelay", default)]
    #[field(kind = Bounded(Bounded::MACRO_DELAY))]
    pub global_delay: i32,
    /// The pause after each key press or typed text, in milliseconds.
    #[serde(
        rename = "keyboarddelay",
        default = "KeyboardDelay::value",
        skip_serializing_if = "KeyboardDelay::is"
    )]
    #[field(kind = Bounded(Bounded::MACRO_DELAY))]
    pub keyboard_delay: i32,
    /// The pause after each mouse press, scroll or move, in milliseconds.
    #[serde(
        rename = "mousedelay",
        default = "MouseDelay::value",
        skip_serializing_if = "MouseDelay::is"
    )]
    #[field(kind = Bounded(Bounded::MACRO_DELAY))]
    pub mouse_delay: i32,
    /// The keys that start the macro.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hotkey: Vec<Key>,
    /// Whether the hotkey fires when pressed or when released.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    pub hotkey_trigger: HotkeyTrigger,
    /// Tags that group the macro.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<TagName>,
    /// The variables the macro declares.
    #[serde(rename = "variables", default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Variables")]
    pub variable_decls: Vec<VariableDecl>,
    /// Runtime store; never persisted.
    #[serde(skip)]
    pub variables: VariableStore,
}

impl crate::Unused for Macro {}

crate::wire_default!(KeyboardDelay: i32 = DEFAULT_KEYBOARD_DELAY);
crate::wire_default!(MouseDelay: i32 = DEFAULT_MOUSE_DELAY);

impl Macro {
    pub fn new(name: impl Into<String>, delay: i32, hotkey: Vec<Key>) -> Self {
        Self {
            name: EntityName::new(name),
            root: root_loop(Vec::new()),
            global_delay: delay,
            keyboard_delay: DEFAULT_KEYBOARD_DELAY,
            mouse_delay: DEFAULT_MOUSE_DELAY,
            hotkey,
            hotkey_trigger: HotkeyTrigger::Press,
            tags: Vec::new(),
            variable_decls: Vec::new(),
            variables: VariableStore::new(),
        }
    }

    pub fn init_runtime_variables(&mut self) {
        let mut vs = VariableStore::new();
        for d in &self.variable_decls {
            if d.name.key().is_empty() || d.initial_value.trim().is_empty() {
                continue;
            }
            vs.set(
                VarName::new(d.name.as_str().trim()),
                d.initial_stored_value(),
            );
        }
        self.variables = vs;
    }

    /// Insert or replace a declaration by name ([`NameKey`]).
    pub fn upsert_variable(&mut self, decl: VariableDecl) {
        if decl.name.key().is_empty() {
            return;
        }
        if let Some(existing) = self.variable_decls.iter_mut().find(|d| d.name == decl.name) {
            *existing = decl;
        } else {
            self.variable_decls.push(decl);
        }
    }

    /// Remove the declaration whose name has `key`. Returns true if removed.
    pub fn remove_variable_decl(&mut self, key: &NameKey) -> bool {
        if key.is_empty() {
            return false;
        }
        let before = self.variable_decls.len();
        self.variable_decls.retain(|d| d.name.key() != key);
        self.variable_decls.len() != before
    }

    /// True when the action tree reads the screen — an Image Search, OCR, or
    /// Find Pixel action — directly or through `Run Macro` references resolved
    /// against `macros` (matched by [`NameKey`]). Cycles and missing targets
    /// are cut like the executor's run stack.
    pub fn uses_screen_capture<'a>(&'a self, macros: &'a [Macro]) -> bool {
        self.any_reached(macros, ActionKind::is_detection)
    }

    /// True when a reached detection polls faster than an accessibility screenshot
    /// ([`crate::SCREENSHOT_MIN_GAP_MS`] at the Android default interval).
    pub fn needs_fast_capture<'a>(&'a self, macros: &'a [Macro]) -> bool {
        self.any_reached(macros, detection_needs_fast_capture)
    }

    fn any_reached<'a>(&'a self, macros: &'a [Macro], pred: fn(&ActionKind) -> bool) -> bool {
        fn rec<'a>(
            macro_: &'a Macro,
            macros: &'a [Macro],
            stack: &mut Vec<&'a NameKey>,
            pred: fn(&ActionKind) -> bool,
        ) -> bool {
            let mut hit = false;
            let mut run_names = Vec::new();
            macro_.root.walk(&mut |action| match &action.kind {
                ActionKind::RunMacro(RunMacro { macro_name }) => {
                    run_names.push(macro_name.key().clone())
                }
                kind if pred(kind) => hit = true,
                _ => {}
            });
            hit || run_names.into_iter().any(|key| {
                if key.is_empty() || stack.contains(&&key) {
                    return false;
                }
                let Some(target) = macros.iter().find(|m| m.name.key() == &key) else {
                    return false;
                };
                stack.push(target.name.key());
                let found = rec(target, macros, stack, pred);
                stack.pop();
                found
            })
        }
        rec(self, macros, &mut vec![self.name.key()], pred)
    }
}

fn detection_needs_fast_capture(kind: &ActionKind) -> bool {
    kind.detection()
        .is_some_and(|detection| detection.wait.needs_fast_capture())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ActionFlags;
    use crate::Loop;
    use crate::RunMacro;
    use crate::{VariableDecl, VariableType};

    #[test]
    fn upsert_and_remove_variable_decl() {
        let mut m = Macro::new("m", 0, vec![]);
        m.upsert_variable(VariableDecl {
            name: "Count".into(),
            type_: VariableType::Number,
            initial_value: "1".into(),
            description: String::new(),
        });
        m.upsert_variable(VariableDecl {
            name: "count".into(),
            type_: VariableType::Number,
            initial_value: "2".into(),
            description: "n".into(),
        });
        assert_eq!(m.variable_decls.len(), 1);
        assert_eq!(m.variable_decls[0].initial_value, "2");
        assert!(m.remove_variable_decl(&NameKey::of("COUNT")));
        assert!(m.variable_decls.is_empty());
    }

    fn find_pixel(name: &str) -> Action {
        Action {
            id: crate::ActionId::new(),
            flags: ActionFlags::default(),
            kind: ActionKind::FindPixel(Box::new(crate::FindPixel {
                name: name.into(),
                target_color: crate::Rgb::WHITE.into(),
                ..Default::default()
            })),
        }
    }

    fn run_macro(name: &str) -> Action {
        Action {
            id: crate::ActionId::new(),
            flags: ActionFlags::default(),
            kind: ActionKind::RunMacro(RunMacro {
                macro_name: EntityName::new(name),
            }),
        }
    }

    fn push(macro_: &mut Macro, action: Action) {
        macro_
            .root
            .children_mut()
            .expect("root children")
            .push(action);
    }

    #[test]
    fn uses_screen_capture_flags_detection_steps() {
        let mut m = Macro::new("m", 0, vec![]);
        assert!(!m.uses_screen_capture(&[]));
        push(&mut m, run_macro("other"));
        assert!(!m.uses_screen_capture(&[]));
        push(&mut m, find_pixel("p"));
        assert!(m.uses_screen_capture(&[]));
    }

    #[test]
    fn uses_screen_capture_follows_run_macro() {
        let mut caller = Macro::new("caller", 0, vec![]);
        push(&mut caller, run_macro("helper"));
        let mut helper = Macro::new("helper", 0, vec![]);
        push(&mut helper, find_pixel("p"));
        let macros = vec![caller.clone(), helper];
        assert!(caller.uses_screen_capture(&macros));
    }

    #[test]
    fn run_macro_reaches_its_macro_by_name_key() {
        let mut caller = Macro::new("caller", 0, vec![]);
        push(&mut caller, run_macro("STRASSE"));
        let mut helper = Macro::new("Straße", 0, vec![]);
        push(&mut helper, find_pixel("p"));
        let macros = vec![caller.clone(), helper];
        assert!(caller.uses_screen_capture(&macros));
    }

    #[test]
    fn uses_screen_capture_cuts_cycles_and_missing_targets() {
        let mut a = Macro::new("a", 0, vec![]);
        push(&mut a, run_macro("a"));
        push(&mut a, run_macro("missing"));
        let macros = vec![a.clone()];
        assert!(!a.uses_screen_capture(&macros));
        assert!(!a.needs_fast_capture(&macros));
    }

    fn fast_pixel(interval_ms: u32, seconds: Option<f64>, mode: crate::RepeatMode) -> Action {
        Action {
            id: crate::ActionId::new(),
            flags: ActionFlags::default(),
            kind: ActionKind::FindPixel(Box::new(crate::FindPixel {
                name: "p".into(),
                target_color: crate::Rgb::WHITE.into(),
                detection: crate::DetectionBranch {
                    wait: crate::WaitTilFoundConfig {
                        repeat_mode: mode,
                        wait_til_found_seconds: crate::Seconds(seconds),
                        wait_til_found_interval_ms: crate::Millis(std::num::NonZeroU32::new(
                            interval_ms,
                        )),
                        max_iterations: None,
                    },
                    ..Default::default()
                },
                ..Default::default()
            })),
        }
    }

    #[test]
    fn needs_fast_capture_flags_a_sub_screenshot_gap() {
        let mut once = Macro::new("once", 0, vec![]);
        push(&mut once, find_pixel("p"));
        assert!(once.uses_screen_capture(&[]));
        assert!(!once.needs_fast_capture(&[]));

        let mut slow = Macro::new("slow", 0, vec![]);
        push(
            &mut slow,
            fast_pixel(0, Some(2.0), crate::RepeatMode::WaitUntilFound),
        );
        assert!(!slow.needs_fast_capture(&[]));

        let mut fast = Macro::new("fast", 0, vec![]);
        push(
            &mut fast,
            fast_pixel(200, Some(2.0), crate::RepeatMode::RepeatUntilFound),
        );
        assert!(fast.needs_fast_capture(&[]));

        let mut capped = Macro::new("capped", 0, vec![]);
        push(
            &mut capped,
            fast_pixel(0, Some(0.2), crate::RepeatMode::WaitUntilFound),
        );
        assert!(capped.needs_fast_capture(&[]));

        let mut wide = Macro::new("wide", 0, vec![]);
        push(
            &mut wide,
            fast_pixel(0, Some(0.4), crate::RepeatMode::WaitWhileFound),
        );
        assert!(!wide.needs_fast_capture(&[]));
    }

    #[test]
    fn needs_fast_capture_follows_run_macro_and_ignores_a_loop_of_one_shots() {
        let mut caller = Macro::new("caller", 0, vec![]);
        push(&mut caller, run_macro("helper"));
        let mut helper = Macro::new("helper", 0, vec![]);
        push(
            &mut helper,
            fast_pixel(200, None, crate::RepeatMode::RepeatWhileFound),
        );
        let macros = vec![caller.clone(), helper];
        assert!(caller.needs_fast_capture(&macros));

        let mut looped = Macro::new("looped", 0, vec![]);
        push(
            &mut looped,
            Action {
                id: crate::ActionId::new(),
                flags: ActionFlags::default(),
                kind: ActionKind::Loop(Loop {
                    name: "n".into(),
                    count: Some(crate::Count::Times(3)),
                    condition: None,
                    subactions: vec![find_pixel("p")],
                }),
            },
        );
        assert!(looped.uses_screen_capture(&[]));
        assert!(!looped.needs_fast_capture(&[]));
    }
}
