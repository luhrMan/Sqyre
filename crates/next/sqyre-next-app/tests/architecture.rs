#![forbid(unsafe_code)]

//! Architecture locks for the sideloaded `crates/next/` tree.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

const OLD_CRATES: &[&str] = &["sqyre-domain", "sqyre-ports"];

const KEPT_CRATES: &[&str] = &[
    "sqyre-capture",
    "sqyre-input",
    "sqyre-hotkeys",
    "sqyre-android",
    "sqyre-match",
    "sqyre-vision",
    "sqyre-update",
    "sqyre-probe",
];

/// Kept crates already moved onto the new domain and ports.
/// Capture names those crates for the Linux input seam `sqyre-input` uses.
const MOVED_CRATES: &[&str] = &[
    "sqyre-android",
    "sqyre-capture",
    "sqyre-hotkeys",
    "sqyre-input",
    "sqyre-match",
    "sqyre-probe",
    "sqyre-vision",
];

const NEXT_CRATE_LAYER_EDGES: &[(&str, &[&str])] = &[
    (
        "sqyre-next-app",
        &[
            "sqyre-next-ui",
            "sqyre-next-theme",
            "sqyre-next-persist",
            "sqyre-next-bridges",
            "sqyre-next-overlay",
            "sqyre-next-executor",
            "sqyre-next-adapters",
            "sqyre-next-domain",
            "sqyre-next-ports",
            "sqyre-next-validate",
            "sqyre-next-serialize",
        ],
    ),
    (
        "sqyre-next-adapters",
        &[
            "sqyre-next-bridges",
            "sqyre-next-domain",
            "sqyre-next-ports",
        ],
    ),
    (
        "sqyre-next-bridges",
        &["sqyre-next-ports", "sqyre-next-domain"],
    ),
    ("sqyre-next-domain", &["sqyre-next-fields-derive"]),
    (
        "sqyre-next-executor",
        &[
            "sqyre-next-ports",
            "sqyre-next-validate",
            "sqyre-next-domain",
        ],
    ),
    (
        "sqyre-next-overlay",
        &[
            "sqyre-next-theme",
            "sqyre-next-persist",
            "sqyre-next-ports",
            "sqyre-next-domain",
            "sqyre-next-adapters",
            "sqyre-next-bridges",
        ],
    ),
    (
        "sqyre-next-persist",
        &[
            "sqyre-next-serialize",
            "sqyre-next-validate",
            "sqyre-next-domain",
        ],
    ),
    ("sqyre-next-fields-derive", &[]),
    (
        "sqyre-next-ports",
        &["sqyre-next-validate", "sqyre-next-domain"],
    ),
    (
        "sqyre-next-serialize",
        &["sqyre-next-validate", "sqyre-next-domain"],
    ),
    ("sqyre-next-validate", &["sqyre-next-domain"]),
    ("sqyre-next-theme", &[]),
    (
        "sqyre-next-ui",
        &[
            "sqyre-next-theme",
            "sqyre-next-domain",
            "sqyre-next-ports",
            "sqyre-next-fields-derive",
        ],
    ),
];

fn workspace_root() -> PathBuf {
    let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for _ in 0..3 {
        assert!(root.pop(), "workspace root");
    }
    root
}

fn next_root() -> PathBuf {
    workspace_root().join("crates/next")
}

fn is_new_crate(name: &str) -> bool {
    name == "sqyre-next" || name.starts_with("sqyre-next-")
}

fn is_old_or_kept_crate(name: &str) -> bool {
    OLD_CRATES.contains(&name) || KEPT_CRATES.contains(&name)
}

fn package_name(package: &Value) -> &str {
    package
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn package_dependencies(package: &Value) -> Vec<String> {
    package
        .get("dependencies")
        .and_then(Value::as_array)
        .map(|deps| {
            deps.iter()
                .filter_map(|dep| dep.get("name").and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn next_packages() -> Vec<Value> {
    let output = std::process::Command::new(option_env!("CARGO").unwrap_or("cargo"))
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
        ])
        .current_dir(workspace_root())
        .output()
        .expect("cargo metadata");

    assert!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let metadata: Value = serde_json::from_slice(&output.stdout).expect("cargo metadata JSON");
    let workspace_members: BTreeSet<String> = metadata
        .get("workspace_members")
        .and_then(Value::as_array)
        .map(|members| {
            members
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    metadata
        .get("packages")
        .and_then(Value::as_array)
        .map(|packages| {
            packages
                .iter()
                .filter(|package| {
                    package
                        .get("id")
                        .and_then(Value::as_str)
                        .is_some_and(|id| workspace_members.contains(id))
                })
                .filter(|package| is_new_crate(package_name(package)))
                .filter(|package| {
                    package
                        .get("manifest_path")
                        .and_then(Value::as_str)
                        .is_some_and(|path| path.replace('\\', "/").contains("/crates/next/"))
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

fn old_and_kept_packages() -> Vec<Value> {
    let output = std::process::Command::new(option_env!("CARGO").unwrap_or("cargo"))
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
        ])
        .current_dir(workspace_root())
        .output()
        .expect("cargo metadata");

    assert!(output.status.success(), "cargo metadata failed");

    let metadata: Value = serde_json::from_slice(&output.stdout).expect("cargo metadata JSON");
    let workspace_members: BTreeSet<String> = metadata
        .get("workspace_members")
        .and_then(Value::as_array)
        .map(|members| {
            members
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    metadata
        .get("packages")
        .and_then(Value::as_array)
        .map(|packages| {
            packages
                .iter()
                .filter(|package| {
                    package
                        .get("id")
                        .and_then(Value::as_str)
                        .is_some_and(|id| workspace_members.contains(id))
                })
                .filter(|package| is_old_or_kept_crate(package_name(package)))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

fn collect_rust_files(dir: &Path, files: &mut Vec<PathBuf>) {
    if !dir.exists() {
        return;
    }

    let entries = std::fs::read_dir(dir).expect("read source directory");
    for entry in entries {
        let entry = entry.expect("source directory entry");
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "target") {
                continue;
            }
            collect_rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

fn rust_files_under(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_rust_files(dir, &mut files);
    files.sort();
    files
}

fn relative_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn bans(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| line.starts_with("{ path ="))
        .map(str::to_string)
        .collect()
}

fn ban_path(line: &str) -> Option<String> {
    let prefix = "{ path = \"";
    let rest = line.trim().strip_prefix(prefix)?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn permitted_disallowed_methods(rel: &str) -> bool {
    let file_name = rel.rsplit('/').next().unwrap_or(rel);
    let in_widgets = rel.contains("/widgets/") || rel.starts_with("widgets/");
    let in_layout = rel.contains("/layout/") || rel.starts_with("layout/");
    let in_surface = rel.contains("/surface/") || rel.starts_with("surface/");
    let in_jobs =
        file_name == "jobs.rs" || file_name == "jobs_mod.rs" || rel.ends_with("/jobs/mod.rs");
    let in_env = rel.ends_with("/src/env.rs")
        || rel.ends_with("/src/env/mod.rs")
        || rel.contains("/src/env/")
        || file_name == "env.rs";
    // The build script cannot call the crate env module.
    let in_build = file_name == "build.rs";

    in_widgets || in_layout || in_surface || in_jobs || in_env || in_build
}

#[test]
fn i24_no_new_crate_depends_on_old_or_kept_and_no_old_or_kept_depends_on_new() {
    for package in next_packages() {
        let source = package_name(&package);
        let source_is_adapters = source == "sqyre-next-adapters";

        for dep in package_dependencies(&package) {
            // Decision 11 (`structure/plans/next-run.md`): until the
            // switch-over the adapters alone name the old domain and
            // ports types the kept crates' API speaks.
            let old_exception =
                source_is_adapters && matches!(dep.as_str(), "sqyre-domain" | "sqyre-ports");
            assert!(
                !OLD_CRATES.contains(&dep.as_str()) || old_exception,
                "I24: new crate `{source}` depends on old crate `{dep}`"
            );
            assert!(
                !KEPT_CRATES.contains(&dep.as_str()) || source_is_adapters,
                "I24: `{source}` depends on kept crate `{dep}`; only sqyre-next-adapters may"
            );
        }
    }

    for package in old_and_kept_packages() {
        let source = package_name(&package);
        for dep in package_dependencies(&package) {
            assert!(
                !is_new_crate(&dep) || MOVED_CRATES.contains(&source),
                "I24: old or kept crate `{source}` depends on new crate `{dep}`"
            );
        }
    }
}

#[test]
fn target_layer_edges_are_allowed() {
    for package in next_packages() {
        let source = package_name(&package);
        let (_, allowed) = NEXT_CRATE_LAYER_EDGES
            .iter()
            .find(|(name, _)| *name == source)
            .unwrap_or_else(|| panic!("new crate `{source}` has no row in NEXT_CRATE_LAYER_EDGES"));

        for dep in package_dependencies(&package) {
            if !is_new_crate(&dep) || dep == source {
                continue;
            }
            assert!(
                allowed.contains(&dep.as_str()),
                "`{source}` has undeclared target-layer edge on `{dep}`"
            );
        }
    }
}

#[test]
fn no_new_crate_depends_on_egui_except_ui_and_overlay() {
    for package in next_packages() {
        let source = package_name(&package);
        if source == "sqyre-next-ui" || source == "sqyre-next-overlay" {
            continue;
        }

        for dep in package_dependencies(&package) {
            assert!(
                dep != "egui"
                    && dep != "eframe"
                    && !dep.starts_with("egui-")
                    && dep != "egui_ltreeview",
                "egui dependency `{dep}` in `{source}`; only sqyre-next-ui/overlay may render"
            );
        }
    }
}

#[test]
fn every_new_crate_forbids_unsafe_code() {
    // `sqyre-next-app` has one FFI item: the `android_main` entry
    // `NativeActivity` calls by name (8a). Its lib root therefore
    // carries `#![deny(unsafe_code)]` with one reasoned
    // `#[expect(unsafe_code)]` on that entry instead of `forbid`.
    // `sqyre-next-overlay` is FFI throughout its platform hosts
    // (X11 / layer-shell / Win32, `next-overlay` commit 2), so its
    // root carries neither; clippy's `undocumented_unsafe_blocks`
    // is its per-block lock.
    let ffi_crates: BTreeSet<&str> = BTreeSet::from(["sqyre-next-app", "sqyre-next-overlay"]);

    for package in next_packages() {
        let name = package_name(&package).to_string();
        if ffi_crates.contains(name.as_str()) {
            continue;
        }

        let manifest_path = PathBuf::from(
            package
                .get("manifest_path")
                .and_then(Value::as_str)
                .expect("manifest_path"),
        );
        let src = manifest_path.parent().expect("package dir").join("src");
        let roots = [src.join("lib.rs"), src.join("main.rs")];
        let mut checked = false;

        for root in roots {
            if !root.exists() {
                continue;
            }
            checked = true;
            let content = std::fs::read_to_string(&root).expect("crate root");
            assert!(
                content
                    .lines()
                    .any(|line| line.trim() == "#![forbid(unsafe_code)]"),
                "{} must start with #![forbid(unsafe_code)]",
                root.display()
            );
        }

        assert!(checked, "new crate `{name}` has no lib.rs or main.rs");
    }
}

#[test]
fn new_crates_have_no_features_except_test_support_and_sandbox() {
    for package in next_packages() {
        let name = package_name(&package);
        let features = package
            .get("features")
            .and_then(Value::as_object)
            .map(|features| features.keys().map(String::as_str).collect::<Vec<_>>())
            .unwrap_or_default();

        for feature in features {
            assert!(
                feature == "test-support" || feature == "sandbox",
                "new crate `{name}` has disallowed feature `{feature}`"
            );
        }
    }
}

#[test]
fn disallowed_methods_overrides_are_only_in_permitted_sites() {
    let root = next_root();
    let marker = concat!("expect(", "clippy::disallowed_methods");

    for path in rust_files_under(&root) {
        let rel = relative_path(&root, &path);
        let content = std::fs::read_to_string(&path).expect("source file");
        for line in content.lines() {
            let trimmed = line.trim_start();
            if !trimmed.starts_with("#[") || !trimmed.contains(marker) {
                continue;
            }
            assert!(
                permitted_disallowed_methods(&rel),
                "{rel}: disallowed-methods override outside widgets/, layout/, surface/, Jobs, env, or build.rs"
            );
        }
    }
}

/// Whether `code` (a trimmed line) starts a `static` item, after any
/// visibility.
fn static_item_start(code: &str, static_keyword: &str) -> bool {
    let rest = code.strip_prefix("pub").map_or(code, |after| {
        let after = after.trim_start();
        match after.strip_prefix('(') {
            Some(scoped) => scoped.split_once(')').map_or(after, |(_, r)| r),
            None => after,
        }
        .trim_start()
    });
    rest.strip_prefix(static_keyword)
        .is_some_and(|after| after.starts_with(' '))
}

#[test]
fn static_item_start_matches_items_not_lifetimes() {
    let kw = concat!("sta", "tic");
    assert!(static_item_start(&format!("{kw} HOOK: X = 1;"), kw));
    assert!(static_item_start(&format!("pub {kw} HOOK: X = 1;"), kw));
    assert!(static_item_start(&format!("pub(crate) {kw} HOOK: X;"), kw));
    assert!(!static_item_start(&format!("fn f(x: &'{kw} str) {{}}"), kw));
    assert!(!static_item_start("let statics = 1;", kw));
}

#[test]
fn no_static_dyn_outside_named_ffi_slots() {
    let root = next_root();
    let named_ffi_slots: BTreeSet<&str> = BTreeSet::new();
    let test_file = relative_path(&root, &root.join("sqyre-next-app/tests/architecture.rs"));
    let static_keyword = concat!("sta", "tic");
    let dyn_keyword = concat!("dy", "n");

    for path in rust_files_under(&root) {
        let rel = relative_path(&root, &path);
        if named_ffi_slots.contains(rel.as_str()) || rel == test_file {
            continue;
        }

        let content = std::fs::read_to_string(&path).expect("source file");
        // A `static` item (not a `'static` lifetime) whose declaration names
        // a trait object. The declaration runs to its `;`.
        let mut in_static = false;
        let mut has_static_dyn = false;
        for line in content.lines() {
            let code = line.split("//").next().unwrap_or("").trim_start();
            if !in_static {
                in_static = static_item_start(code, static_keyword);
            }
            if in_static {
                has_static_dyn |= code
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|word| word == dyn_keyword);
                if code.contains(';') {
                    in_static = false;
                }
            }
        }

        assert!(!has_static_dyn, "{rel}: static dyn outside named FFI slots");
    }
}

#[test]
fn sqyre_next_ui_has_no_egui_type_in_public_items() {
    let root = next_root().join("sqyre-next-ui/src");
    if !root.exists() {
        return;
    }

    for path in rust_files_under(&root) {
        let rel = relative_path(&next_root(), &path);
        let content = std::fs::read_to_string(&path).expect("source file");
        for line in content.lines() {
            let trimmed = line.trim_start();
            if !trimmed.starts_with("pub ") {
                continue;
            }
            assert!(
                !trimmed.contains("egui"),
                "{rel}: egui type in public item: {trimmed}"
            );
        }
    }
}

#[test]
fn widget_ids_are_paths_not_ad_hoc_egui_ids() {
    let root = next_root();
    let widgets = root.join("sqyre-next-ui/src");
    for path in rust_files_under(&widgets) {
        let rel = relative_path(&root, &path);
        let content = std::fs::read_to_string(&path).expect("source file");
        assert!(
            !content.contains("egui::Id::new") && !content.contains("egui::Id::from"),
            "{rel}: widget ids must be Path, not ad-hoc egui ids"
        );
    }
}

#[test]
fn next_clippy_config_extends_root_and_widens_egui_bans() {
    let root = workspace_root();
    let root_bans =
        bans(&std::fs::read_to_string(root.join("clippy.toml")).expect("root clippy.toml"));
    let next_path = next_root().join("clippy.toml");
    let next_text = std::fs::read_to_string(&next_path).expect("crates/next/clippy.toml");
    let next_bans = bans(&next_text);

    let next_paths = next_bans
        .iter()
        .filter_map(|ban| ban_path(ban))
        .collect::<Vec<_>>();
    let root_paths = root_bans
        .iter()
        .filter_map(|ban| ban_path(ban))
        .collect::<Vec<_>>();

    let missing_from_root: Vec<_> = root_paths
        .iter()
        .filter(|path| !next_paths.contains(*path))
        .collect();
    assert!(
        missing_from_root.is_empty(),
        "crates/next/clippy.toml lacks root bans {missing_from_root:#?}"
    );

    for builder in [
        "egui::Panel::left",
        "egui::Window::new",
        "egui::Popup::new",
        "egui::Modal::new",
        "egui::Area::new",
        "egui::ScrollArea::new",
        "egui::Grid::new",
        "egui::Context::data",
        "egui::Context::data_mut",
        "egui::Ui::data",
        "egui::Ui::data_mut",
        "std::env::var",
        "std::env::var_os",
        "std::env::vars",
        "std::env::vars_os",
    ] {
        assert!(
            next_paths.iter().any(|path| path == builder),
            "crates/next/clippy.toml lacks `{builder}`"
        );
    }

    for builder in [
        "egui::Panel",
        "egui::Window",
        "egui::Popup",
        "egui::Modal",
        "egui::Area",
        "egui::ScrollArea",
        "egui::Grid",
    ] {
        assert!(
            next_paths.iter().any(|path| path.starts_with(builder)),
            "crates/next/clippy.toml lacks raw builder bans for `{builder}`"
        );
    }
}

#[test]
fn sqyre_next_app_repeats_next_bans_and_adds_thread_spawn_bans() {
    let next_text =
        std::fs::read_to_string(next_root().join("clippy.toml")).expect("crates/next/clippy.toml");
    let app_text = std::fs::read_to_string(next_root().join("sqyre-next-app/clippy.toml"))
        .expect("sqyre-next-app/clippy.toml");

    let app_bans = bans(&app_text);
    let missing = bans(&next_text)
        .into_iter()
        .filter(|ban| !app_bans.contains(ban))
        .collect::<Vec<_>>();
    assert!(
        missing.is_empty(),
        "app clippy.toml lacks base bans {missing:#?}"
    );

    let app_paths = app_bans
        .iter()
        .filter_map(|ban| ban_path(ban))
        .collect::<Vec<_>>();
    for required in ["std::thread::spawn", "std::thread::Builder::spawn"] {
        assert!(
            app_paths.iter().any(|path| path == required),
            "app clippy.toml lacks `{required}`"
        );
    }
}

#[test]
fn sqyre_next_app_itself_names_no_egui() {
    let app = next_packages()
        .into_iter()
        .find(|package| package_name(package) == "sqyre-next-app")
        .expect("sqyre-next-app package");

    let deps = package_dependencies(&app);
    assert!(!deps.iter().any(|dep| dep == "egui"));
}
