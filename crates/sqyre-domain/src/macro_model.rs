//! Macro aggregate.

use crate::RunMacro;
use crate::{
    kind, root_loop, Action, ActionKind, Entities, EntityName, Key, NameKey, TagName, VariableDecl,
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

/// A macro: its root loop of actions, its own settings, and the variables
/// it declares.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct Macro {
    /// The loop every action of the macro sits in.
    pub root: Action,
    /// How and when the macro runs.
    #[serde(flatten)]
    pub meta: MacroMeta,
    /// The variables the macro declares.
    #[serde(
        rename = "variables",
        default,
        skip_serializing_if = "Entities::is_empty"
    )]
    #[field(label = "Variables")]
    pub variable_decls: Entities<kind::Variable, VariableDecl>,
    /// Runtime store; never persisted.
    #[serde(skip)]
    pub variables: VariableStore,
}

/// A macro's own settings: how and when it runs. Its actions and variables
/// are not among them; they change one by one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct MacroMeta {
    /// The pause after every action, in milliseconds.
    #[serde(rename = "globaldelay", default)]
    #[field(kind = Bounded(Bounded::MACRO_DELAY), section = "Delays")]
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
    #[field(section = "Trigger")]
    pub hotkey: Vec<Key>,
    /// Whether the hotkey fires when pressed or when released.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    pub hotkey_trigger: HotkeyTrigger,
    /// Tags that group the macro.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(section = "Grouping")]
    pub tags: Vec<TagName>,
}

impl crate::Unused for MacroMeta {}

impl Default for MacroMeta {
    fn default() -> Self {
        Self {
            global_delay: 0,
            keyboard_delay: DEFAULT_KEYBOARD_DELAY,
            mouse_delay: DEFAULT_MOUSE_DELAY,
            hotkey: Vec::new(),
            hotkey_trigger: HotkeyTrigger::Press,
            tags: Vec::new(),
        }
    }
}

impl crate::Unused for Macro {}

crate::wire_default!(KeyboardDelay: i32 = DEFAULT_KEYBOARD_DELAY);
crate::wire_default!(MouseDelay: i32 = DEFAULT_MOUSE_DELAY);

impl Macro {
    pub fn new(delay: i32, hotkey: Vec<Key>) -> Self {
        Self::with_meta(MacroMeta {
            global_delay: delay,
            hotkey,
            ..MacroMeta::default()
        })
    }

    /// A macro with settings `meta`, an empty root loop and no variables.
    pub fn with_meta(meta: MacroMeta) -> Self {
        Self {
            root: root_loop(Vec::new()),
            meta,
            variable_decls: Entities::new(),
            variables: VariableStore::new(),
        }
    }

    /// The values the macro's variables start with: each declared
    /// variable that has an initial value.
    pub fn initial_variables(&self) -> VariableStore {
        let mut vs = VariableStore::new();
        for (name, d) in self.variable_decls.iter() {
            if name.key().is_empty() || d.initial_value.trim().is_empty() {
                continue;
            }
            vs.set(
                EntityName::<kind::Variable>::new(name.as_str().trim()),
                d.initial_stored_value(),
            );
        }
        vs
    }

    /// Gives every action and variable a new identity: a copy's are not
    /// the originals.
    pub fn renew_ids(&mut self) {
        self.root.reassign_uids();
        self.variable_decls.renew_ids();
    }

    pub fn init_runtime_variables(&mut self) {
        self.variables = self.initial_variables();
    }

    /// True when the action tree reads the screen — an Image Search, OCR, or
    /// Find Pixel action — directly or through `Run Macro` references resolved
    /// against `macros` (matched by [`NameKey`]). Cycles and missing targets
    /// are cut like the executor's run stack.
    pub fn uses_screen_capture<'a>(&'a self, macros: &'a Entities<kind::Macro, Macro>) -> bool {
        self.any_reached(macros, ActionKind::is_detection)
    }

    /// True when a reached detection polls faster than an accessibility screenshot
    /// ([`crate::SCREENSHOT_MIN_GAP_MS`] at the Android default interval).
    pub fn needs_fast_capture<'a>(&'a self, macros: &'a Entities<kind::Macro, Macro>) -> bool {
        self.any_reached(macros, detection_needs_fast_capture)
    }

    /// Whether `pred` holds for an action of this macro or of a macro it
    /// runs, however deep; each macro is visited once per path.
    fn any_reached<'a>(
        &'a self,
        macros: &'a Entities<kind::Macro, Macro>,
        pred: fn(&ActionKind) -> bool,
    ) -> bool {
        fn rec<'a>(
            macro_: &'a Macro,
            macros: &'a Entities<kind::Macro, Macro>,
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
                let (Some(name), Some(target)) = (macros.name(&key), macros.get(&key)) else {
                    return false;
                };
                stack.push(name.key());
                let found = rec(target, macros, stack, pred);
                stack.pop();
                found
            })
        }
        rec(self, macros, &mut Vec::new(), pred)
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

    fn find_pixel(name: &str) -> Action {
        Action {
            id: crate::EntityId::new(),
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
            id: crate::EntityId::new(),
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

    /// The macros, each under its name.
    fn named(macros: &[(&str, &Macro)]) -> Entities<kind::Macro, Macro> {
        macros
            .iter()
            .map(|(name, m)| (EntityName::new(*name), (*m).clone()))
            .collect()
    }

    #[test]
    fn uses_screen_capture_flags_detection_steps() {
        let mut m = Macro::new(0, vec![]);
        assert!(!m.uses_screen_capture(&Entities::new()));
        push(&mut m, run_macro("other"));
        assert!(!m.uses_screen_capture(&Entities::new()));
        push(&mut m, find_pixel("p"));
        assert!(m.uses_screen_capture(&Entities::new()));
    }

    #[test]
    fn uses_screen_capture_follows_run_macro() {
        let mut caller = Macro::new(0, vec![]);
        push(&mut caller, run_macro("helper"));
        let mut helper = Macro::new(0, vec![]);
        push(&mut helper, find_pixel("p"));
        let macros = named(&[("caller", &caller), ("helper", &helper)]);
        assert!(caller.uses_screen_capture(&macros));
    }

    #[test]
    fn run_macro_reaches_its_macro_by_name_key() {
        let mut caller = Macro::new(0, vec![]);
        push(&mut caller, run_macro("STRASSE"));
        let mut helper = Macro::new(0, vec![]);
        push(&mut helper, find_pixel("p"));
        let macros = named(&[("caller", &caller), ("Straße", &helper)]);
        assert!(caller.uses_screen_capture(&macros));
    }

    #[test]
    fn uses_screen_capture_cuts_cycles_and_missing_targets() {
        let mut a = Macro::new(0, vec![]);
        push(&mut a, run_macro("a"));
        push(&mut a, run_macro("missing"));
        let macros = named(&[("a", &a)]);
        assert!(!a.uses_screen_capture(&macros));
        assert!(!a.needs_fast_capture(&macros));
    }

    fn fast_pixel(interval_ms: u32, seconds: Option<f64>, mode: crate::RepeatMode) -> Action {
        Action {
            id: crate::EntityId::new(),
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
        let mut once = Macro::new(0, vec![]);
        push(&mut once, find_pixel("p"));
        assert!(once.uses_screen_capture(&Entities::new()));
        assert!(!once.needs_fast_capture(&Entities::new()));

        let mut slow = Macro::new(0, vec![]);
        push(
            &mut slow,
            fast_pixel(0, Some(2.0), crate::RepeatMode::WaitUntilFound),
        );
        assert!(!slow.needs_fast_capture(&Entities::new()));

        let mut fast = Macro::new(0, vec![]);
        push(
            &mut fast,
            fast_pixel(200, Some(2.0), crate::RepeatMode::RepeatUntilFound),
        );
        assert!(fast.needs_fast_capture(&Entities::new()));

        let mut capped = Macro::new(0, vec![]);
        push(
            &mut capped,
            fast_pixel(0, Some(0.2), crate::RepeatMode::WaitUntilFound),
        );
        assert!(capped.needs_fast_capture(&Entities::new()));

        let mut wide = Macro::new(0, vec![]);
        push(
            &mut wide,
            fast_pixel(0, Some(0.4), crate::RepeatMode::WaitWhileFound),
        );
        assert!(!wide.needs_fast_capture(&Entities::new()));
    }

    #[test]
    fn needs_fast_capture_follows_run_macro_and_ignores_a_loop_of_one_shots() {
        let mut caller = Macro::new(0, vec![]);
        push(&mut caller, run_macro("helper"));
        let mut helper = Macro::new(0, vec![]);
        push(
            &mut helper,
            fast_pixel(200, None, crate::RepeatMode::RepeatWhileFound),
        );
        let macros = named(&[("caller", &caller), ("helper", &helper)]);
        assert!(caller.needs_fast_capture(&macros));

        let mut looped = Macro::new(0, vec![]);
        push(
            &mut looped,
            Action {
                id: crate::EntityId::new(),
                flags: ActionFlags::default(),
                kind: ActionKind::Loop(Loop {
                    name: "n".into(),
                    count: Some(crate::Count::Times(3)),
                    condition: None,
                    subactions: vec![find_pixel("p")],
                }),
            },
        );
        assert!(looped.uses_screen_capture(&Entities::new()));
        assert!(!looped.needs_fast_capture(&Entities::new()));
    }
}
