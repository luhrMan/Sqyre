//! Rules on what the workspace's Rust sources may say, read from their
//! tokens: comments and strings never count, macro bodies do.

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::Visit;
use syn::{Meta, Token};

use super::{crates_dir, relative_path, rust_files_under};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    Deprecated,
    SerdeAlias,
    PubUseRename,
    PlatformCfgMacro,
    PlatformCapture,
    DerivePrivate,
}

impl Rule {
    fn message(self) -> &'static str {
        match self {
            Rule::Deprecated => "compatibility shim: delete the old item and move its callers",
            Rule::SerdeAlias => "serde alias: stored formats change directly",
            Rule::PubUseRename => "`pub use … as …` without a #[cfg]: rename the item itself",
            Rule::PlatformCfgMacro => "platform check in cfg!: use a #[cfg] module",
            Rule::PlatformCapture => "platform capture module: use sqyre-capture's neutral API",
            Rule::DerivePrivate => "derive support path outside generated code",
        }
    }

    /// Whether the rule binds the file at `rel`, a path under `crates/`.
    fn binds(self, rel: &str) -> bool {
        match self {
            Rule::Deprecated | Rule::SerdeAlias | Rule::PubUseRename | Rule::PlatformCfgMacro => {
                true
            }
            // The other crates that may depend on capture host platform code.
            Rule::PlatformCapture => rel.starts_with("sqyre-app/"),
            // The derives generate these paths; the domain and the ui crate
            // define them in their `lib.rs`.
            Rule::DerivePrivate => {
                !rel.starts_with("sqyre-fields-derive/")
                    && rel != "sqyre-domain/src/lib.rs"
                    && rel != "sqyre-ui/src/lib.rs"
            }
        }
    }
}

#[derive(Debug)]
struct Finding {
    line: usize,
    rule: Rule,
}

/// Every place in `source` that matches a rule, whatever file it is in.
fn findings(source: &str) -> syn::Result<Vec<Finding>> {
    let mut findings = Vec::new();
    scan_tokens(source.parse()?, &mut findings);
    let mut renames = PubUseRenames(&mut findings);
    renames.visit_file(&syn::parse_file(source)?);
    findings.sort_by_key(|finding| finding.line);
    Ok(findings)
}

fn scan_tokens(stream: TokenStream, findings: &mut Vec<Finding>) {
    let tokens: Vec<TokenTree> = stream.into_iter().collect();
    for (i, token) in tokens.iter().enumerate() {
        let rest = &tokens[i + 1..];
        let rule = match token {
            TokenTree::Group(group) => {
                scan_tokens(group.stream(), findings);
                None
            }
            TokenTree::Ident(ident) if ident == "__private" => Some(Rule::DerivePrivate),
            TokenTree::Ident(ident) if ident == "cfg" && names_a_platform(rest) => {
                Some(Rule::PlatformCfgMacro)
            }
            TokenTree::Ident(ident) if ident == "sqyre_capture" && enters_a_platform(rest) => {
                Some(Rule::PlatformCapture)
            }
            TokenTree::Punct(punct) if punct.as_char() == '#' => {
                attribute(rest).and_then(|meta| attribute_rule(&meta))
            }
            TokenTree::Ident(_) | TokenTree::Punct(_) | TokenTree::Literal(_) => None,
        };
        if let Some(rule) = rule {
            let line = token.span().start().line;
            findings.push(Finding { line, rule });
        }
    }
}

fn is_punct(token: &TokenTree, wanted: char) -> bool {
    matches!(token, TokenTree::Punct(punct) if punct.as_char() == wanted)
}

fn any_ident(stream: TokenStream, wanted: &[&str]) -> bool {
    stream.into_iter().any(|token| match token {
        TokenTree::Ident(ident) => wanted.iter().any(|name| ident == name),
        TokenTree::Group(group) => any_ident(group.stream(), wanted),
        TokenTree::Punct(_) | TokenTree::Literal(_) => false,
    })
}

/// Whether the tokens after `cfg` are `!(…)` with a platform in the predicate.
fn names_a_platform(after_cfg: &[TokenTree]) -> bool {
    match after_cfg {
        [bang, TokenTree::Group(predicate), ..] if is_punct(bang, '!') => any_ident(
            predicate.stream(),
            &["target_os", "target_family", "windows", "unix"],
        ),
        _ => false,
    }
}

/// Whether the tokens after `sqyre_capture` lead into one of its platform
/// modules: `::linux`, or `::{…, linux::…}`.
fn enters_a_platform(after_crate: &[TokenTree]) -> bool {
    let is_module = |token: &TokenTree| {
        matches!(token, TokenTree::Ident(ident)
            if ["linux", "win", "android"].iter().any(|name| ident == name))
    };
    match after_crate {
        [a, b, next, ..] if is_punct(a, ':') && is_punct(b, ':') => match next {
            TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => {
                let tokens: Vec<TokenTree> = group.stream().into_iter().collect();
                tokens
                    .split(|token| is_punct(token, ','))
                    .any(|entry| entry.first().is_some_and(is_module))
            }
            _ => is_module(next),
        },
        _ => false,
    }
}

/// The attribute whose tokens follow a `#`, if they are one.
fn attribute(after_hash: &[TokenTree]) -> Option<Meta> {
    let body = match after_hash {
        [bang, body, ..] if is_punct(bang, '!') => body,
        [body, ..] => body,
        [] => return None,
    };
    match body {
        TokenTree::Group(group) if group.delimiter() == Delimiter::Bracket => {
            syn::parse2(group.stream()).ok()
        }
        _ => None,
    }
}

fn attribute_rule(meta: &Meta) -> Option<Rule> {
    if meta.path().is_ident("deprecated") {
        return Some(Rule::Deprecated);
    }
    let Meta::List(list) = meta else {
        return None;
    };
    if list.path.is_ident("serde") {
        return any_ident(list.tokens.clone(), &["alias"]).then_some(Rule::SerdeAlias);
    }
    if list.path.is_ident("cfg_attr") {
        let parts = list
            .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            .ok()?;
        // The first part is the predicate.
        return parts.iter().skip(1).find_map(attribute_rule);
    }
    None
}

/// Finds `pub use a as b`. Behind its own `#[cfg]` the new name is a
/// platform's public name, not a second name for one item.
struct PubUseRenames<'a>(&'a mut Vec<Finding>);

impl<'ast> Visit<'ast> for PubUseRenames<'_> {
    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        let gated = item.attrs.iter().any(|attr| attr.path().is_ident("cfg"));
        if matches!(item.vis, syn::Visibility::Public(_)) && !gated {
            syn::visit::visit_item_use(self, item);
        }
    }

    fn visit_use_rename(&mut self, rename: &'ast syn::UseRename) {
        self.0.push(Finding {
            line: rename.span().start().line,
            rule: Rule::PubUseRename,
        });
    }
}

#[test]
fn sources_follow_the_source_rules() {
    let root = crates_dir();
    let mut broken = Vec::new();
    for path in rust_files_under(&root) {
        let rel = relative_path(&root, &path);
        let source = std::fs::read_to_string(&path).expect("source file");
        let found = findings(&source).unwrap_or_else(|e| panic!("{rel}: {e}"));
        broken.extend(
            found
                .iter()
                .filter(|finding| finding.rule.binds(&rel))
                .map(|finding| {
                    format!("crates/{rel}:{}: {}", finding.line, finding.rule.message())
                }),
        );
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

/// The rules `source` breaks, in line order.
fn rules(source: &str) -> Vec<Rule> {
    findings(source)
        .expect("test source parses")
        .iter()
        .map(|finding| finding.rule)
        .collect()
}

#[test]
fn a_finding_names_its_line() {
    let found = findings("fn a() {}\n\n#[deprecated]\nfn b() {}\n").expect("test source parses");
    assert_eq!(found[0].line, 3);
}

#[test]
fn comments_and_strings_break_no_rule() {
    assert_eq!(
        rules(
            r##"
            //! `cfg!(windows)` and `#[deprecated]`
            /// pub use a as b;
            const A: &str = "#[deprecated] cfg!(unix) __private sqyre_capture::linux::x";
            "##
        ),
        []
    );
}

#[test]
fn deprecated_items_are_shims() {
    assert_eq!(rules("#[deprecated] fn a() {}"), [Rule::Deprecated]);
    assert_eq!(
        rules("#[cfg_attr(windows, deprecated(note = \"x\"))] fn a() {}"),
        [Rule::Deprecated]
    );
    assert_eq!(
        rules("macro_rules! m { () => { #[deprecated] fn a() {} } }"),
        [Rule::Deprecated]
    );
    assert_eq!(rules("#[allow(deprecated)] fn a() {}"), []);
}

#[test]
fn serde_aliases_are_found_anywhere_in_the_attribute() {
    assert_eq!(
        rules("struct A { #[serde(alias = \"b\")] a: u8 }"),
        [Rule::SerdeAlias]
    );
    assert_eq!(
        rules("struct A { #[serde(\n    default,\n    alias = \"b\"\n)] a: u8 }"),
        [Rule::SerdeAlias]
    );
    assert_eq!(rules("struct A { #[serde(rename = \"alias\")] a: u8 }"), []);
}

#[test]
fn a_public_rename_needs_its_own_cfg() {
    assert_eq!(rules("pub use a as b;"), [Rule::PubUseRename]);
    assert_eq!(rules("pub use a::{b, c::{d as e}};"), [Rule::PubUseRename]);
    assert_eq!(rules("#[cfg(windows)] pub use a as b;"), []);
    assert_eq!(rules("use a as b; pub(crate) use c as d; pub use e;"), []);
}

#[test]
fn cfg_macros_may_not_name_a_platform() {
    assert_eq!(
        rules("fn a() -> bool { cfg!(target_os = \"linux\") }"),
        [Rule::PlatformCfgMacro]
    );
    assert_eq!(
        rules("fn a() { println!(\"{}\", cfg!(not(windows))); }"),
        [Rule::PlatformCfgMacro]
    );
    assert_eq!(
        rules("#[cfg(windows)] fn a() -> bool { cfg!(debug_assertions) }"),
        []
    );
}

#[test]
fn platform_capture_modules_are_found_in_paths_and_groups() {
    assert_eq!(
        rules("use sqyre_capture::linux::x11;"),
        [Rule::PlatformCapture]
    );
    assert_eq!(
        rules("use sqyre_capture::{OsCapture, linux::x11};"),
        [Rule::PlatformCapture]
    );
    assert_eq!(
        rules("fn a() { sqyre_capture::linux::x11::open() }"),
        [Rule::PlatformCapture]
    );
    assert_eq!(rules("use sqyre_capture::{OsCapture, OsWindows};"), []);
    assert!(Rule::PlatformCapture.binds("sqyre-app/src/main.rs"));
    assert!(!Rule::PlatformCapture.binds("sqyre-overlay/src/host.rs"));
}

#[test]
fn derive_support_paths_belong_to_generated_code() {
    assert_eq!(
        rules("use sqyre_domain::__private::FieldSpec;"),
        [Rule::DerivePrivate]
    );
    assert!(Rule::DerivePrivate.binds("sqyre-app/src/lib.rs"));
    assert!(!Rule::DerivePrivate.binds("sqyre-ui/src/lib.rs"));
    assert!(!Rule::DerivePrivate.binds("sqyre-fields-derive/src/lib.rs"));
}
