//! Macro aggregate.

use crate::{
    kind, root_loop, Action, Entities, EntityName, Key, TagName, VariableDecl, VariableStore,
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
    /// Whether the hotkey is turned off: it stays set, and starts nothing.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(not_in_form)]
    pub hotkey_off: bool,
    /// Whether the macro has a button on the closed macro list's strip.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(not_in_form)]
    pub favorite: bool,
    /// Tags that group the macro.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(section = "Grouping", kind = Tags(crate::EntityKind::Macro))]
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
            hotkey_off: false,
            favorite: false,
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
}
