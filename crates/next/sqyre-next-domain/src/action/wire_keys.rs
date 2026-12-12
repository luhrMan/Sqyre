//! Single registry for ActionKind wire `type` strings.
//!
//! Generates the fieldless [`ActionType`] (with its wire keys) and
//! [`ActionKind::action_type`] / [`ActionKind::type_key`] so those cannot
//! drift apart. Serde derives the same keys from the variant names
//! (`rename_all = "lowercase"`); the golden fixture test pins them together.

use super::ActionKind;

macro_rules! define_action_wire_keys {
    ($($Variant:ident => $key:literal,)+) => {
        /// Which [`ActionKind`] variant an action is, without its fields: the
        /// key for taxonomy metadata (label, icon, color, delay class).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum ActionType {
            $($Variant,)+
        }

        impl ActionType {
            /// Every type, in wire order (not picker order).
            pub const ALL: &'static [ActionType] = &[
                $(Self::$Variant,)+
            ];

            /// Wire `type` string.
            pub fn key(self) -> &'static str {
                match self {
                    $(Self::$Variant => $key,)+
                }
            }

            /// Type for a wire `type` string.
            pub fn from_key(key: &str) -> Option<Self> {
                match key {
                    $($key => Some(Self::$Variant),)+
                    _ => None,
                }
            }
        }

        impl ActionKind {
            pub fn action_type(&self) -> ActionType {
                match self {
                    $(Self::$Variant { .. } => ActionType::$Variant,)+
                }
            }

            /// Wire `type` string of this kind.
            pub fn type_key(&self) -> &'static str {
                self.action_type().key()
            }
        }
    };
}

define_action_wire_keys! {
    Move => "move",
    Click => "click",
    Scroll => "scroll",
    Key => "key",
    Type => "type",
    ImageSearch => "imagesearch",
    Ocr => "ocr",
    FindPixel => "findpixel",
    SetVariable => "setvariable",
    SaveVariable => "savevariable",
    Loop => "loop",
    While => "while",
    LoopJump => "loopjump",
    ForEachRow => "foreachrow",
    ForEachCell => "foreachcell",
    Conditional => "conditional",
    Wait => "wait",
    Prompt => "prompt",
    FocusWindow => "focuswindow",
    RunMacro => "runmacro",
    NavigateSelect => "navigateselect",
    NavigateKey => "navigatekey",
}
