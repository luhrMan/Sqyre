//! Branch shape and child access on [`ActionKind`].

use super::*;

impl ActionKind {
    pub fn is_branch(&self) -> bool {
        matches!(
            self,
            Self::Loop { .. }
                | Self::While { .. }
                | Self::Conditional { .. }
                | Self::ImageSearch(_)
                | Self::Ocr(_)
                | Self::FindPixel(_)
                | Self::ForEachRow { .. }
                | Self::ForEachCell { .. }
                | Self::NavigateSelect(_)
                | Self::NavigateKey { .. }
        )
    }

    pub fn is_detection(&self) -> bool {
        matches!(
            self,
            Self::ImageSearch(_) | Self::Ocr(_) | Self::FindPixel(_)
        )
    }

    pub fn has_else_folder(&self) -> bool {
        matches!(
            self,
            Self::Conditional { .. } | Self::ImageSearch(_) | Self::Ocr(_) | Self::FindPixel(_)
        )
    }

    pub fn else_actions(&self) -> Option<&[Action]> {
        match self {
            Self::Conditional { else_actions, .. } => Some(else_actions),
            Self::ImageSearch(d) => Some(&d.detection.else_actions),
            Self::Ocr(d) => Some(&d.detection.else_actions),
            Self::FindPixel(d) => Some(&d.detection.else_actions),
            _ => None,
        }
    }

    pub fn else_actions_mut(&mut self) -> Option<&mut Vec<Action>> {
        match self {
            Self::Conditional { else_actions, .. } => Some(else_actions),
            Self::ImageSearch(d) => Some(&mut d.detection.else_actions),
            Self::Ocr(d) => Some(&mut d.detection.else_actions),
            Self::FindPixel(d) => Some(&mut d.detection.else_actions),
            _ => None,
        }
    }

    pub fn detection(&self) -> Option<&DetectionBranch> {
        match self {
            Self::ImageSearch(d) => Some(&d.detection),
            Self::Ocr(d) => Some(&d.detection),
            Self::FindPixel(d) => Some(&d.detection),
            _ => None,
        }
    }

    pub fn detection_mut(&mut self) -> Option<&mut DetectionBranch> {
        match self {
            Self::ImageSearch(d) => Some(&mut d.detection),
            Self::Ocr(d) => Some(&mut d.detection),
            Self::FindPixel(d) => Some(&mut d.detection),
            _ => None,
        }
    }

    pub fn children(&self) -> &[Action] {
        match self {
            Self::Loop { subactions, .. }
            | Self::While { subactions, .. }
            | Self::Conditional { subactions, .. }
            | Self::ForEachRow { subactions, .. }
            | Self::ForEachCell { subactions, .. }
            | Self::NavigateKey { subactions, .. } => subactions,
            Self::ImageSearch(d) => &d.detection.subactions,
            Self::Ocr(d) => &d.detection.subactions,
            Self::FindPixel(d) => &d.detection.subactions,
            Self::NavigateSelect(data) => &data.subactions,
            _ => &[],
        }
    }

    pub fn children_mut(&mut self) -> Option<&mut Vec<Action>> {
        match self {
            Self::Loop { subactions, .. }
            | Self::While { subactions, .. }
            | Self::Conditional { subactions, .. }
            | Self::ForEachRow { subactions, .. }
            | Self::ForEachCell { subactions, .. }
            | Self::NavigateKey { subactions, .. } => Some(subactions),
            Self::ImageSearch(d) => Some(&mut d.detection.subactions),
            Self::Ocr(d) => Some(&mut d.detection.subactions),
            Self::FindPixel(d) => Some(&mut d.detection.subactions),
            Self::NavigateSelect(data) => Some(&mut data.subactions),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(key: &str) -> ActionKind {
        ActionKind::blank(ActionType::from_key(key).unwrap_or_else(|| panic!("no type {key}")))
    }

    const BRANCH_KEYS: &[&str] = &[
        "loop",
        "while",
        "conditional",
        "imagesearch",
        "ocr",
        "findpixel",
        "foreachrow",
        "foreachcell",
        "navigateselect",
        "navigatekey",
    ];

    const LEAF_KEYS: &[&str] = &[
        "wait",
        "prompt",
        "move",
        "click",
        "key",
        "type",
        "setvariable",
        "savevariable",
        "focuswindow",
        "runmacro",
        "loopjump",
    ];

    #[test]
    fn is_branch_matches_branch_kinds_only() {
        for key in BRANCH_KEYS {
            assert!(kind(key).is_branch(), "{key}");
        }
        for key in LEAF_KEYS {
            assert!(!kind(key).is_branch(), "{key}");
        }
    }

    #[test]
    fn detection_flags_only_searches() {
        for key in ["imagesearch", "ocr", "findpixel"] {
            let mut k = kind(key);
            assert!(k.is_detection(), "{key}");
            assert!(k.has_else_folder(), "{key}");
            assert!(k.detection().is_some(), "{key}");
            assert!(k.detection_mut().is_some(), "{key}");
            assert!(k.else_actions().is_some(), "{key}");
            assert!(k.else_actions_mut().is_some(), "{key}");
        }
        for key in ["conditional", "loop", "while", "wait"] {
            let mut k = kind(key);
            assert!(!k.is_detection(), "{key}");
            assert!(k.detection().is_none(), "{key}");
            assert!(k.detection_mut().is_none(), "{key}");
        }
        // Conditional is not a detection but still exposes an else folder.
        let conditional = kind("conditional");
        assert!(!conditional.is_detection());
        assert!(conditional.has_else_folder());
        assert!(conditional.else_actions().is_some());
        assert!(!kind("loop").has_else_folder());
        assert!(kind("loop").else_actions().is_none());
        assert!(kind("wait").else_actions_mut().is_none());
    }

    #[test]
    fn else_folder_hidden_until_enabled_and_disable_keeps_children() {
        let mut action = Action::new(kind("conditional"));
        assert!(!action.disabled);
        assert!(!action.else_folder_visible());
        assert!(action.enable_else_folder());
        assert!(action.else_folder_visible());
        assert!(!action.enable_else_folder());
        action
            .else_children_mut()
            .unwrap()
            .push(crate::Action::new(kind("wait")));
        assert!(action.disable_else_folder());
        assert!(!action.else_folder_visible());
        assert_eq!(action.else_children().unwrap().len(), 1);
        assert!(!action.disable_else_folder());

        let mut legacy = Action::new(kind("conditional"));
        legacy
            .else_children_mut()
            .unwrap()
            .push(crate::Action::new(kind("wait")));
        assert!(legacy.else_enabled.is_none());
        assert!(legacy.else_folder_visible());
        assert!(!Action::new(kind("wait")).else_folder_visible());
        assert!(!Action::new(kind("loop")).enable_else_folder());
    }

    #[test]
    fn else_actions_mut_writes_into_kind() {
        let mut k = kind("conditional");
        k.else_actions_mut()
            .unwrap()
            .push(crate::Action::new(kind("wait")));
        assert_eq!(k.else_actions().unwrap().len(), 1);

        let mut search = kind("findpixel");
        search
            .else_actions_mut()
            .unwrap()
            .push(crate::Action::new(kind("wait")));
        assert_eq!(search.else_actions().unwrap().len(), 1);
    }

    #[test]
    fn children_accessors_cover_each_container() {
        // Subactions containers (blanks may seed children, e.g. ForEachCell).
        for key in [
            "loop",
            "while",
            "conditional",
            "foreachrow",
            "foreachcell",
            "navigatekey",
        ] {
            let mut k = kind(key);
            let before = k.children().len();
            k.children_mut()
                .unwrap_or_else(|| panic!("{key} children_mut"))
                .push(crate::Action::new(kind("wait")));
            assert_eq!(k.children().len(), before + 1, "{key}");
        }
        // Detection-backed containers.
        for key in ["imagesearch", "ocr", "findpixel"] {
            let mut k = kind(key);
            let before = k.children().len();
            k.children_mut()
                .unwrap_or_else(|| panic!("{key} children_mut"))
                .push(crate::Action::new(kind("wait")));
            assert_eq!(k.children().len(), before + 1, "{key}");
        }
        // NavigateSelect children live on the boxed data.
        let mut nav = kind("navigateselect");
        nav.children_mut()
            .unwrap()
            .push(crate::Action::new(kind("wait")));
        assert_eq!(nav.children().len(), 1);
        // Leaf kinds expose no children.
        let mut wait = kind("wait");
        assert!(wait.children().is_empty());
        assert!(wait.children_mut().is_none());
    }
}
