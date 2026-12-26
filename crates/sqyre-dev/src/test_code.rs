//! Which source lines of a crate are compiled only for tests.
//!
//! Follows the crate's `mod` declarations, so a file is test code because its
//! module is declared under `#[cfg(test)]`, whatever the file is called.

use std::collections::{HashMap, HashSet};
use std::io;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, Lit, Meta, Token};

/// Directories whose files are test, bench or example targets of their own.
const TEST_TARGET_DIRS: &[&str] = &["tests", "benches", "examples"];

#[derive(Debug, thiserror::Error)]
pub(crate) enum SourceError {
    #[error("cannot read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("cannot parse {}", path.display())]
    Parse {
        path: PathBuf,
        #[source]
        source: syn::Error,
    },
    #[error("{} declares `mod {name}`, which has no file", path.display())]
    MissingModule { path: PathBuf, name: String },
    #[error(
        "{} is in the coverage report but in no module of its crate; is the report out of date?",
        path.display()
    )]
    Unreachable { path: PathBuf },
}

/// The sources of one crate, told apart by whether they ship.
#[derive(Debug, Default)]
pub(crate) struct CrateSources {
    root: PathBuf,
    /// Shipped files, with the lines in them that only tests compile.
    shipped: HashMap<PathBuf, Vec<RangeInclusive<usize>>>,
    test_only: HashSet<PathBuf>,
}

impl CrateSources {
    /// Reads every module of the crate whose `Cargo.toml` is in `root`.
    pub(crate) fn read(root: &Path) -> Result<Self, SourceError> {
        let mut sources = Self {
            root: root.to_path_buf(),
            ..Self::default()
        };
        let mut targets = vec![
            root.join("build.rs"),
            root.join("src/lib.rs"),
            root.join("src/main.rs"),
        ];
        let bins = root.join("src/bin");
        if bins.is_dir() {
            let read_error = |source| SourceError::Read {
                path: bins.clone(),
                source,
            };
            for entry in std::fs::read_dir(&bins).map_err(read_error)? {
                let path = entry.map_err(read_error)?.path();
                if path.extension().is_some_and(|extension| extension == "rs") {
                    targets.push(path);
                }
            }
        }
        for target in targets.iter().filter(|target| target.is_file()) {
            sources.read_module(target, parent(target), false)?;
        }
        Ok(sources)
    }

    /// The lines of `path` that do not ship. An error when no module of the
    /// crate is in that file.
    pub(crate) fn test_lines(&self, path: &Path) -> Result<TestLines<'_>, SourceError> {
        let in_test_target = path.strip_prefix(&self.root).is_ok_and(|rel| {
            TEST_TARGET_DIRS
                .iter()
                .any(|dir| rel.starts_with(Path::new(dir)))
        });
        // A file declared both ways ships.
        if let Some(ranges) = self.shipped.get(path) {
            Ok(TestLines::Some(ranges))
        } else if in_test_target || self.test_only.contains(path) {
            Ok(TestLines::All)
        } else {
            Err(SourceError::Unreachable {
                path: path.to_path_buf(),
            })
        }
    }

    /// Reads the module in `path`, whose own `mod` files are under `children`.
    fn read_module(
        &mut self,
        path: &Path,
        children: &Path,
        test_only: bool,
    ) -> Result<(), SourceError> {
        let text = std::fs::read_to_string(path).map_err(|source| SourceError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        let file = syn::parse_file(&text).map_err(|source| SourceError::Parse {
            path: path.to_path_buf(),
            source,
        })?;
        let test_only = test_only || is_test_only(&file.attrs);
        let mut scan = Scan::default();
        scan.visit_file(&file);
        if test_only {
            self.test_only.insert(path.to_path_buf());
        } else {
            self.shipped.insert(path.to_path_buf(), scan.test_ranges);
        }
        for module in scan.modules {
            let test_only = test_only || module.test_only;
            let mut dir = children.to_path_buf();
            dir.extend(&module.inside);
            if let Some(file) = &module.path {
                let base = if module.inside.is_empty() {
                    parent(path)
                } else {
                    &dir
                };
                let file = base.join(file);
                self.read_module(&file, parent(&file), test_only)?;
                continue;
            }
            let children = dir.join(&module.name);
            let file = [
                dir.join(format!("{}.rs", module.name)),
                children.join("mod.rs"),
            ]
            .into_iter()
            .find(|file| file.is_file())
            .ok_or_else(|| SourceError::MissingModule {
                path: path.to_path_buf(),
                name: module.name.clone(),
            })?;
            self.read_module(&file, &children, test_only)?;
        }
        Ok(())
    }
}

/// The lines of one file that only tests compile.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TestLines<'a> {
    All,
    Some(&'a [RangeInclusive<usize>]),
}

impl TestLines<'_> {
    pub(crate) fn contains(&self, line: usize) -> bool {
        match self {
            TestLines::All => true,
            TestLines::Some(ranges) => ranges.iter().any(|range| range.contains(&line)),
        }
    }
}

fn parent(path: &Path) -> &Path {
    path.parent().unwrap_or(Path::new(""))
}

/// A `mod name;` whose body is in another file.
#[derive(Debug)]
struct ModuleFile {
    name: String,
    /// The inline modules around the declaration, outermost first.
    inside: Vec<String>,
    /// The `#[path = "…"]` it carries.
    path: Option<String>,
    test_only: bool,
}

#[derive(Default)]
struct Scan {
    test_ranges: Vec<RangeInclusive<usize>>,
    modules: Vec<ModuleFile>,
    inside: Vec<String>,
    in_test_code: bool,
}

impl Scan {
    /// Visits what `node` holds, as test code when its attributes say so.
    fn enter(&mut self, attrs: &[Attribute], node: &impl Spanned, visit: impl FnOnce(&mut Self)) {
        let outer = self.in_test_code;
        if !outer && is_test_only(attrs) {
            let span: proc_macro2::Span = node.span();
            self.test_ranges.push(span.start().line..=span.end().line);
            self.in_test_code = true;
        }
        visit(self);
        self.in_test_code = outer;
    }
}

/// Visitor methods for the syntax nodes that can carry a `#[cfg]`.
macro_rules! enter_nodes {
    ($($method:ident: $node:ident),+ $(,)?) => {
        $(fn $method(&mut self, node: &'ast syn::$node) {
            self.enter(&node.attrs, node, |scan| visit::$method(scan, node));
        })+
    };
}

impl<'ast> Visit<'ast> for Scan {
    enter_nodes! {
        visit_arm: Arm,
        visit_expr_block: ExprBlock,
        visit_expr_call: ExprCall,
        visit_expr_if: ExprIf,
        visit_expr_macro: ExprMacro,
        visit_expr_method_call: ExprMethodCall,
        visit_field: Field,
        visit_field_value: FieldValue,
        visit_impl_item_const: ImplItemConst,
        visit_impl_item_fn: ImplItemFn,
        visit_item_const: ItemConst,
        visit_item_enum: ItemEnum,
        visit_item_fn: ItemFn,
        visit_item_impl: ItemImpl,
        visit_item_macro: ItemMacro,
        visit_item_static: ItemStatic,
        visit_item_struct: ItemStruct,
        visit_item_trait: ItemTrait,
        visit_item_use: ItemUse,
        visit_local: Local,
        visit_stmt_macro: StmtMacro,
        visit_trait_item_fn: TraitItemFn,
        visit_variant: Variant,
    }

    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        self.enter(&node.attrs, node, |scan| {
            let name = node.ident.to_string();
            let name = name.trim_start_matches("r#").to_owned();
            if node.content.is_some() {
                scan.inside.push(name);
                visit::visit_item_mod(scan, node);
                scan.inside.pop();
            } else {
                scan.modules.push(ModuleFile {
                    name,
                    inside: scan.inside.clone(),
                    path: node.attrs.iter().find_map(path_attribute),
                    test_only: scan.in_test_code,
                });
            }
        });
    }
}

fn path_attribute(attr: &Attribute) -> Option<String> {
    match &attr.meta {
        Meta::NameValue(pair) if pair.path.is_ident("path") => string_literal(&pair.value),
        _ => None,
    }
}

fn string_literal(value: &Expr) -> Option<String> {
    match value {
        Expr::Lit(literal) => match &literal.lit {
            Lit::Str(text) => Some(text.value()),
            _ => None,
        },
        _ => None,
    }
}

/// Whether an item with `attrs` is compiled only for tests.
fn is_test_only(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("test")
            || (attr.path().is_ident("cfg")
                && attr
                    .parse_args::<Meta>()
                    .is_ok_and(|predicate| needs_test(&predicate)))
    })
}

/// Whether a `cfg` predicate can hold only in a test build. `test-support` is
/// the feature that lends one crate's fakes to another crate's tests.
fn needs_test(predicate: &Meta) -> bool {
    match predicate {
        Meta::Path(path) => path.is_ident("test"),
        Meta::NameValue(pair) => {
            pair.path.is_ident("feature")
                && string_literal(&pair.value).is_some_and(|feature| feature == "test-support")
        }
        Meta::List(list) => {
            let Ok(parts) = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            else {
                return false;
            };
            if list.path.is_ident("all") {
                parts.iter().any(needs_test)
            } else {
                list.path.is_ident("any") && !parts.is_empty() && parts.iter().all(needs_test)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A crate made of `files`, as paths under its root and their text.
    fn crate_of(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("temp dir");
        for (path, text) in files {
            let path = dir.path().join(path);
            std::fs::create_dir_all(parent(&path)).expect("source dir");
            std::fs::write(path, text).expect("source file");
        }
        dir
    }

    /// The test-only lines among the first ten of `lib.rs` holding `source`.
    fn test_lines(source: &str) -> Vec<usize> {
        let dir = crate_of(&[("src/lib.rs", source)]);
        let sources = CrateSources::read(dir.path()).expect("crate reads");
        let lines = sources
            .test_lines(&dir.path().join("src/lib.rs"))
            .expect("lib.rs is in the crate");
        (1..=10).filter(|line| lines.contains(*line)).collect()
    }

    fn is_test_file(dir: &tempfile::TempDir, path: &str) -> bool {
        let sources = CrateSources::read(dir.path()).expect("crate reads");
        sources
            .test_lines(&dir.path().join(path))
            .expect("file is in the crate")
            == TestLines::All
    }

    #[test]
    fn a_test_item_covers_its_attributes_through_its_last_line() {
        assert_eq!(
            test_lines("fn a() {}\n#[cfg(test)]\nmod tests {\n    fn b() {}\n}\nfn c() {}\n"),
            [2, 3, 4, 5]
        );
        assert_eq!(test_lines("#[cfg(test)]\nuse a::b;\nfn c() {}\n"), [1, 2]);
    }

    #[test]
    fn braces_in_strings_do_not_end_a_test_item() {
        assert_eq!(
            test_lines("#[cfg(test)]\nfn a() {\n    b(\"}\");\n    c();\n}\nfn d() {}\n"),
            [1, 2, 3, 4, 5]
        );
    }

    #[test]
    fn test_methods_and_statements_count_inside_shipped_code() {
        assert_eq!(
            test_lines("impl A {\n    #[cfg(test)]\n    fn b() {}\n    fn c() {}\n}\n"),
            [2, 3]
        );
        assert_eq!(
            test_lines("fn a() {\n    #[cfg(test)]\n    b();\n    c();\n}\n"),
            [2, 3]
        );
    }

    #[test]
    fn only_predicates_that_need_a_test_build_count() {
        assert_eq!(test_lines("#[cfg(all(test, unix))] fn a() {}"), [1]);
        assert_eq!(
            test_lines("#[cfg(any(test, feature = \"test-support\"))] fn a() {}"),
            [1]
        );
        assert_eq!(test_lines("#[test] fn a() {}"), [1]);
        assert_eq!(test_lines("#[cfg(any(test, windows))] fn a() {}"), [0; 0]);
        assert_eq!(test_lines("#[cfg(not(test))] fn a() {}"), [0; 0]);
        assert_eq!(test_lines("#[cfg(feature = \"other\")] fn a() {}"), [0; 0]);
    }

    #[test]
    fn a_module_file_is_test_code_by_its_declaration_not_its_name() {
        let dir = crate_of(&[
            (
                "src/lib.rs",
                "#[cfg(test)] mod snapshot; mod test_named; mod area;",
            ),
            ("src/snapshot.rs", "mod inner;"),
            ("src/snapshot/inner.rs", ""),
            ("src/test_named.rs", ""),
            ("src/area/mod.rs", "mod deep;"),
            ("src/area/deep.rs", "#[cfg(test)] mod tests;"),
            ("src/area/deep/tests.rs", ""),
        ]);
        for path in [
            "src/snapshot.rs",
            "src/snapshot/inner.rs",
            "src/area/deep/tests.rs",
        ] {
            assert!(is_test_file(&dir, path), "{path}");
        }
        for path in ["src/test_named.rs", "src/area/mod.rs", "src/area/deep.rs"] {
            assert!(!is_test_file(&dir, path), "{path}");
        }
    }

    #[test]
    fn path_attributes_and_inline_modules_are_followed() {
        let dir = crate_of(&[
            ("src/lib.rs", "mod a; mod outer { mod nested; }"),
            (
                "src/a.rs",
                "#[cfg(test)] #[path = \"a_checks.rs\"] mod checks;",
            ),
            ("src/a_checks.rs", ""),
            ("src/outer/nested.rs", ""),
        ]);
        assert!(is_test_file(&dir, "src/a_checks.rs"));
        assert!(!is_test_file(&dir, "src/outer/nested.rs"));
    }

    #[test]
    fn test_targets_are_test_code_and_bins_ship() {
        let dir = crate_of(&[("src/bin/tool.rs", "fn main() {}"), ("tests/it.rs", "")]);
        assert!(is_test_file(&dir, "tests/it.rs"));
        assert!(!is_test_file(&dir, "src/bin/tool.rs"));
    }

    #[test]
    fn unknown_and_missing_files_are_errors() {
        let dir = crate_of(&[("src/lib.rs", "")]);
        let sources = CrateSources::read(dir.path()).expect("crate reads");
        assert!(matches!(
            sources.test_lines(&dir.path().join("src/gone.rs")),
            Err(SourceError::Unreachable { .. })
        ));
        let dir = crate_of(&[("src/lib.rs", "mod gone;")]);
        assert!(matches!(
            CrateSources::read(dir.path()),
            Err(SourceError::MissingModule { .. })
        ));
    }
}
