//! Page navigation (sqyre-lite): which page is displayed + back history.
//!
//! App-layer routing, separate from the `ui::nav` *widgets*. **Not** `ui::nav`'s
//! nav-menu model — this tracks which construction `Page` is active, not which
//! buttons are shown. Nav widgets only emit a target; this state interprets it.

use super::pages::Page;

/// Page-routing state for the app.
///
/// `active` = what's being displayed; `history` = page back-stack (separate
/// concern). Since every page shares the same layout, only `active` changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageNav {
    active: Page,
    history: Vec<Page>,
}

impl PageNav {
    /// Start on `page` with an empty back-stack.
    pub fn new(page: Page) -> Self {
        Self {
            active: page,
            history: Vec::new(),
        }
    }

    /// The page currently being displayed.
    pub fn active(&self) -> Page {
        self.active
    }

    /// Navigate to `page`, remembering the current page for back.
    ///
    /// No-op if already on `page`.
    pub fn navigate_to(&mut self, page: Page) {
        if page == self.active {
            return;
        }
        self.history.push(self.active);
        self.active = page;
    }

    /// Whether page back is available.
    pub fn can_go_back(&self) -> bool {
        !self.history.is_empty()
    }

    /// Return to the previous page. No-op at root.
    pub fn go_back(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.active = previous;
        }
    }
}

impl Default for PageNav {
    fn default() -> Self {
        Self::new(Page::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigate_to_pushes_history_and_go_back_restores() {
        let mut nav = PageNav::new(Page::MainPage);
        assert_eq!(nav.active(), Page::MainPage);
        assert!(!nav.can_go_back());

        nav.navigate_to(Page::Settings);
        assert_eq!(nav.active(), Page::Settings);
        assert!(nav.can_go_back());

        nav.navigate_to(Page::DataEditor);
        assert_eq!(nav.active(), Page::DataEditor);

        nav.go_back();
        assert_eq!(nav.active(), Page::Settings);
        nav.go_back();
        assert_eq!(nav.active(), Page::MainPage);
        assert!(!nav.can_go_back());
        nav.go_back(); // no-op at root
        assert_eq!(nav.active(), Page::MainPage);
    }

    #[test]
    fn navigate_to_current_page_is_noop() {
        let mut nav = PageNav::new(Page::MainPage);
        nav.navigate_to(Page::MainPage);
        assert_eq!(nav.active(), Page::MainPage);
        assert!(!nav.can_go_back());
    }
}
