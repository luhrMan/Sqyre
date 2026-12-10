//! Which catalog programs the Data Editor lists, and catalog-wide item tags.

use sqyre_domain::{GENERAL_PROGRAM, TEMPORARY_PROGRAM};
use sqyre_persist::CatalogView;

/// Recording scratch program — omitted from Data Editor lists and selectors.
pub(crate) fn is_editor_listed_program(name: &str) -> bool {
    name != TEMPORARY_PROGRAM
}

pub(crate) fn editor_program_names(catalog: CatalogView<'_>) -> impl Iterator<Item = &String> {
    catalog
        .program_names()
        .filter(|n| is_editor_listed_program(n))
}

/// Program a program dropdown defaults to: `General` when seeded, else the
/// first listed program.
pub(crate) fn default_editor_program(catalog: CatalogView<'_>) -> Option<String> {
    if catalog.get(GENERAL_PROGRAM).is_some() {
        return Some(GENERAL_PROGRAM.to_string());
    }
    editor_program_names(catalog).next().cloned()
}

/// Sorted unique tags across all editor-listed programs.
pub(crate) fn collect_all_item_tags(catalog: CatalogView<'_>) -> Vec<String> {
    crate::macro_page::meta::unique_sorted(
        editor_program_names(catalog)
            .filter_map(|n| catalog.get(n))
            .flat_map(|p| p.items.values().flat_map(|it| it.tags.iter().cloned()))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_persist::ProgramCatalog;

    #[test]
    fn editor_lists_omit_temporary_program() {
        let mut cat = ProgramCatalog::default();
        cat.apply(&[sqyre_persist::EntityOp::create_program("Game")])
            .unwrap();
        let mut library = sqyre_persist::Library::new(Vec::new(), Default::default(), cat);
        library.reset_recording_program().unwrap();
        let cat = library.catalog().clone();
        let names: Vec<_> = editor_program_names(CatalogView::from(&cat))
            .map(|s| s.as_str())
            .collect();
        assert_eq!(names, ["Game"]);
        assert!(!is_editor_listed_program(TEMPORARY_PROGRAM));
        assert!(is_editor_listed_program("Game"));
    }
}
