//! Page navigation (sqyre-lite): which page is displayed.
//!
//! App-layer routing, separate from `ui::*` widgets. **Not** nav-menu model;
//! this tracks which construction `Page` is active. Nav widgets only emit a
//! target; this state interprets it. No back-stack: every page is one tab away.

use super::pages::Page;

/// Page-routing state for the app: `active` = what's being displayed.
///
/// Since every page shares the same layout, only `active` changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageNav {
    active: Page,
}

impl PageNav {
    /// Start on `page`.
    pub fn new(page: Page) -> Self {
        Self { active: page }
    }

    /// The page currently being displayed.
    pub fn active(&self) -> Page {
        self.active
    }

    /// Navigate to `page`. No-op if already on `page`.
    pub fn navigate_to(&mut self, page: Page) {
        self.active = page;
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
    fn navigate_to_sets_active_page() {
        let mut nav = PageNav::new(Page::MainPage);
        assert_eq!(nav.active(), Page::MainPage);

        nav.navigate_to(Page::Settings);
        assert_eq!(nav.active(), Page::Settings);

        nav.navigate_to(Page::DataEditor);
        assert_eq!(nav.active(), Page::DataEditor);
    }

    #[test]
    fn navigate_to_current_page_is_noop() {
        let mut nav = PageNav::new(Page::MainPage);
        nav.navigate_to(Page::MainPage);
        assert_eq!(nav.active(), Page::MainPage);
    }
}
