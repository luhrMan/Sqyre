//! Single registry for ActionKind wire `type` strings.
//!
//! Generates serde discriminant tags, the fieldless [`ActionType`] (with its
//! wire keys), and [`ActionKind::action_type`] / [`ActionKind::type_key`] so
//! those cannot drift apart.

use super::ActionKind;
use serde::{Deserialize, Serialize};

macro_rules! define_action_wire_keys {
    (
        $(fields $Fields:ident => $fkey:literal / $FTag:ident,)+
        $(newtype $Newtype:ident => $nkey:literal / $NTag:ident,)+
        $(unit $Unit:ident => $ukey:literal / $UTag:ident,)*
    ) => {
        $(
            #[derive(Debug, Clone, Copy, Serialize, Deserialize)]
            pub(super) enum $FTag {
                #[serde(rename = $fkey)]
                Tag,
            }
        )+
        $(
            #[derive(Debug, Clone, Copy, Serialize, Deserialize)]
            pub(super) enum $NTag {
                #[serde(rename = $nkey)]
                Tag,
            }
        )+
        $(
            #[derive(Debug, Clone, Copy, Serialize, Deserialize)]
            pub(super) enum $UTag {
                #[serde(rename = $ukey)]
                Tag,
            }
        )*

        /// Which [`ActionKind`] variant an action is, without its fields: the
        /// key for taxonomy metadata (label, icon, color, delay class).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum ActionType {
            $($Fields,)+
            $($Newtype,)+
            $($Unit,)*
        }

        impl ActionType {
            /// Every type, in wire order (not picker order).
            pub const ALL: &'static [ActionType] = &[
                $(Self::$Fields,)+
                $(Self::$Newtype,)+
                $(Self::$Unit,)*
            ];

            /// Wire `type` string.
            pub fn key(self) -> &'static str {
                match self {
                    $(Self::$Fields => $fkey,)+
                    $(Self::$Newtype => $nkey,)+
                    $(Self::$Unit => $ukey,)*
                }
            }

            /// Type for a wire `type` string.
            pub fn from_key(key: &str) -> Option<Self> {
                match key {
                    $($fkey => Some(Self::$Fields),)+
                    $($nkey => Some(Self::$Newtype),)+
                    $($ukey => Some(Self::$Unit),)*
                    _ => None,
                }
            }
        }

        impl ActionKind {
            pub fn action_type(&self) -> ActionType {
                match self {
                    $(Self::$Fields { .. } => ActionType::$Fields,)+
                    $(Self::$Newtype(_) => ActionType::$Newtype,)+
                    $(Self::$Unit => ActionType::$Unit,)*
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
    fields Loop => "loop" / TagLoop,
    fields While => "while" / TagWhile,
    fields Conditional => "conditional" / TagConditional,
    fields ImageSearch => "imagesearch" / TagImageSearch,
    fields Ocr => "ocr" / TagOcr,
    fields FindPixel => "findpixel" / TagFindPixel,
    fields ForEachRow => "foreachrow" / TagForEachRow,
    fields ForEachCell => "foreachcell" / TagForEachCell,
    fields Wait => "wait" / TagWait,
    fields Prompt => "prompt" / TagPrompt,
    fields Move => "move" / TagMove,
    fields Click => "click" / TagClick,
    fields Key => "key" / TagKey,
    fields Type => "type" / TagType,
    fields SetVariable => "setvariable" / TagSetVariable,
    fields SaveVariable => "savevariable" / TagSaveVariable,
    fields FocusWindow => "focuswindow" / TagFocusWindow,
    fields RunMacro => "runmacro" / TagRunMacro,
    fields NavigateKey => "navigatekey" / TagNavigateKey,
    fields LoopJump => "loopjump" / TagLoopJump,
    newtype NavigateSelect => "navigateselect" / TagNavigateSelect,
}
