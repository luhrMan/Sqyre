#![forbid(unsafe_code)]

//! Architecture locks for the workspace crates.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

#[path = "architecture/source_rules.rs"]
mod source_rules;

const PLATFORM_CRATES: &[&str] = &[
    "sqyre-capture",
    "sqyre-input",
    "sqyre-hotkeys",
    "sqyre-android",
    "sqyre-match",
    "sqyre-vision",
    "sqyre-update",
    "sqyre-probe",
];

/// Platform crates that speak the rewritten domain and ports.
/// Capture names those crates for the Linux input seam `sqyre-input` uses.
const PORTED_PLATFORM_CRATES: &[&str] = &[
    "sqyre-android",
    "sqyre-capture",
    "sqyre-hotkeys",
    "sqyre-input",
    "sqyre-match",
    "sqyre-probe",
    "sqyre-vision",
];

const CRATE_LAYER_EDGES: &[(&str, &[&str])] = &[
    (
        "sqyre-app",
        &[
            "sqyre-ui",
            "sqyre-theme",
            "sqyre-persist",
            "sqyre-bridges",
            "sqyre-overlay",
            "sqyre-executor",
            "sqyre-domain",
            "sqyre-ports",
            "sqyre-validate",
            "sqyre-serialize",
        ],
    ),
    ("sqyre-bridges", &["sqyre-ports", "sqyre-domain"]),
    // Developer commands: no crate depends on it, and it ships nowhere.
    ("sqyre-dev", &[]),
    ("sqyre-domain", &["sqyre-fields-derive"]),
    (
        "sqyre-executor",
        &["sqyre-ports", "sqyre-validate", "sqyre-domain"],
    ),
    (
        "sqyre-overlay",
        &[
            "sqyre-theme",
            "sqyre-persist",
            "sqyre-ports",
            "sqyre-domain",
            "sqyre-bridges",
        ],
    ),
    (
        "sqyre-persist",
        &["sqyre-serialize", "sqyre-validate", "sqyre-domain"],
    ),
    ("sqyre-fields-derive", &[]),
    ("sqyre-ports", &["sqyre-validate", "sqyre-domain"]),
    ("sqyre-serialize", &["sqyre-validate", "sqyre-domain"]),
    ("sqyre-validate", &["sqyre-domain"]),
    ("sqyre-theme", &[]),
    (
        "sqyre-ui",
        &[
            "sqyre-theme",
            "sqyre-domain",
            "sqyre-ports",
            "sqyre-fields-derive",
        ],
    ),
];

fn workspace_root() -> PathBuf {
    let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for _ in 0..2 {
        assert!(root.pop(), "workspace root");
    }
    root
}

fn crates_dir() -> PathBuf {
    workspace_root().join("crates")
}

fn core_crate_roots() -> Vec<PathBuf> {
    let root = crates_dir();
    [
        "sqyre-app",
        "sqyre-bridges",
        "sqyre-dev",
        "sqyre-domain",
        "sqyre-executor",
        "sqyre-fields-derive",
        "sqyre-overlay",
        "sqyre-persist",
        "sqyre-ports",
        "sqyre-serialize",
        "sqyre-theme",
        "sqyre-ui",
        "sqyre-validate",
    ]
    .into_iter()
    .map(|name| root.join(name))
    .collect()
}

fn rust_files_in_core_crates() -> Vec<PathBuf> {
    let mut files = Vec::new();
    for root in core_crate_roots() {
        collect_rust_files(&root, &mut files);
    }
    files.sort();
    files
}

fn is_core_crate(name: &str) -> bool {
    matches!(
        name,
        "sqyre-app"
            | "sqyre-bridges"
            | "sqyre-dev"
            | "sqyre-domain"
            | "sqyre-executor"
            | "sqyre-fields-derive"
            | "sqyre-overlay"
            | "sqyre-persist"
            | "sqyre-ports"
            | "sqyre-serialize"
            | "sqyre-theme"
            | "sqyre-ui"
            | "sqyre-validate"
    )
}

fn is_platform_crate(name: &str) -> bool {
    PLATFORM_CRATES.contains(&name)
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

/// What a cargo command prints about the workspace.
fn cargo(args: &[&str]) -> String {
    let output = std::process::Command::new(option_env!("CARGO").unwrap_or("cargo"))
        .args(args)
        .current_dir(workspace_root())
        .output()
        .expect("cargo runs");
    assert!(
        output.status.success(),
        "cargo {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("cargo prints UTF-8")
}

fn cargo_metadata() -> Value {
    let metadata = cargo(&[
        "metadata",
        "--format-version",
        "1",
        "--no-deps",
        "--offline",
    ]);
    serde_json::from_str(&metadata).expect("cargo metadata JSON")
}

fn core_packages() -> Vec<Value> {
    let metadata = cargo_metadata();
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
                .filter(|package| is_core_crate(package_name(package)))
                .filter(|package| {
                    package
                        .get("manifest_path")
                        .and_then(Value::as_str)
                        .is_some_and(|path| path.replace('\\', "/").contains("/crates/"))
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

fn platform_packages() -> Vec<Value> {
    let metadata = cargo_metadata();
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
                .filter(|package| is_platform_crate(package_name(package)))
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
fn platform_crate_edges_follow_the_layers() {
    // The app builds services from the platform crates, and the overlay
    // hosts reach capture and android directly. Platform crates
    // that speak the rewritten domain and ports may name those crates.
    // sqyre-dev numbers releases by the updater's own version rule.
    const PLATFORM_DEPENDENTS: &[&str] = &["sqyre-app", "sqyre-dev", "sqyre-overlay"];

    for package in core_packages() {
        let source = package_name(&package);

        for dep in package_dependencies(&package) {
            assert!(
                !PLATFORM_CRATES.contains(&dep.as_str()) || PLATFORM_DEPENDENTS.contains(&source),
                "`{source}` depends on platform crate `{dep}`; only the app, overlay and sqyre-dev may"
            );
        }
    }

    for package in platform_packages() {
        let source = package_name(&package);
        for dep in package_dependencies(&package) {
            assert!(
                !is_core_crate(&dep) || PORTED_PLATFORM_CRATES.contains(&source),
                "platform crate `{source}` depends on core crate `{dep}`"
            );
        }
    }
}

#[test]
fn target_layer_edges_are_allowed() {
    for package in core_packages() {
        let source = package_name(&package);
        let (_, allowed) = CRATE_LAYER_EDGES
            .iter()
            .find(|(name, _)| *name == source)
            .unwrap_or_else(|| panic!("core crate `{source}` has no row in CRATE_LAYER_EDGES"));

        for dep in package_dependencies(&package) {
            if !is_core_crate(&dep) || dep == source {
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
fn no_core_crate_depends_on_egui_except_ui_and_overlay() {
    for package in core_packages() {
        let source = package_name(&package);
        if source == "sqyre-ui" || source == "sqyre-overlay" {
            continue;
        }

        for dep in package_dependencies(&package) {
            assert!(
                dep != "egui"
                    && dep != "eframe"
                    && !dep.starts_with("egui-")
                    && dep != "egui_ltreeview",
                "egui dependency `{dep}` in `{source}`; only sqyre-ui/overlay may render"
            );
        }
    }
}

#[test]
fn every_core_crate_forbids_unsafe_code() {
    // `sqyre-app` has one FFI item: the `android_main` entry
    // `NativeActivity` calls by name. Its lib root therefore
    // carries `#![deny(unsafe_code)]` with one reasoned
    // `#[expect(unsafe_code)]` on that entry instead of `forbid`.
    // `sqyre-overlay` is FFI throughout its platform hosts
    // (X11 / layer-shell / Win32), so its
    // root carries neither; clippy's `undocumented_unsafe_blocks`
    // is its per-block lock.
    let ffi_crates: BTreeSet<&str> = BTreeSet::from(["sqyre-app", "sqyre-overlay"]);

    for package in core_packages() {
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

        assert!(checked, "core crate `{name}` has no lib.rs or main.rs");
    }
}

#[test]
fn core_crates_have_no_features_except_test_support() {
    for package in core_packages() {
        let name = package_name(&package);
        let features = package
            .get("features")
            .and_then(Value::as_object)
            .map(|features| features.keys().map(String::as_str).collect::<Vec<_>>())
            .unwrap_or_default();

        for feature in features {
            assert!(
                feature == "test-support",
                "core crate `{name}` has disallowed feature `{feature}`"
            );
        }
    }
}

/// `test-support` lends one crate's fakes to another crate's tests, so only
/// dev-dependencies may turn it on.
#[test]
fn no_shipped_dependency_turns_on_test_support() {
    // `normal` leaves out dev-dependencies; `features` prints each feature an
    // edge turns on, and not the ones a crate only declares.
    let tree = cargo(&["tree", "--workspace", "-e", "normal,features"]);
    assert!(
        tree.contains("sqyre-ports feature \"default\""),
        "cargo tree prints features another way now:\n{tree}"
    );
    let on: Vec<&str> = tree
        .lines()
        .filter(|line| line.contains("test-support"))
        .collect();
    assert!(on.is_empty(), "{}", on.join("\n"));
}

#[test]
fn disallowed_methods_overrides_are_only_in_permitted_sites() {
    let root = crates_dir();
    let marker = concat!("expect(", "clippy::disallowed_methods");

    for path in rust_files_in_core_crates() {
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
    let root = crates_dir();
    let named_ffi_slots: BTreeSet<&str> = BTreeSet::new();
    let test_file = relative_path(&root, &root.join("sqyre-app/tests/architecture.rs"));
    let static_keyword = concat!("sta", "tic");
    let dyn_keyword = concat!("dy", "n");

    for path in rust_files_in_core_crates() {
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
fn sqyre_ui_has_no_egui_type_in_public_items() {
    let root = crates_dir().join("sqyre-ui/src");
    if !root.exists() {
        return;
    }

    for path in rust_files_under(&root) {
        let rel = relative_path(&crates_dir(), &path);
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
    let root = crates_dir();
    let widgets = root.join("sqyre-ui/src");
    for path in rust_files_under(&widgets) {
        let rel = relative_path(&root, &path);
        let content = std::fs::read_to_string(&path).expect("source file");
        assert!(
            !content.contains("egui::Id::new") && !content.contains("egui::Id::from"),
            "{rel}: widget ids must be Path, not ad-hoc egui ids"
        );
    }
}

/// The lengths typed into `code`: the arguments of `Points::measured`
/// holding a number that does not scale (`* 0.5`, `/ 2.0`) a measured one.
fn typed_in_lengths(code: &str) -> Vec<&str> {
    let arguments = code.split("Points::measured(").skip(1).map(|rest| {
        let mut depth = 1;
        let end = rest.find(|c| {
            depth += i32::from(c == '(') - i32::from(c == ')');
            depth == 0
        });
        &rest[..end.unwrap_or(rest.len())]
    });
    arguments
        .filter(|argument| {
            argument.char_indices().any(|(at, c)| {
                let before = &argument[..at];
                let starts_number = c.is_ascii_digit()
                    && !before.ends_with(|c: char| c.is_alphanumeric() || "_.".contains(c));
                starts_number && !before.trim_end().ends_with(['*', '/'])
            })
        })
        .collect()
}

#[test]
fn typed_in_lengths_are_told_from_scaled_ones() {
    let typed = "Points::measured(6.0); Points::measured(if best { 2.0 } else { w });";
    assert_eq!(
        typed_in_lengths(typed),
        ["6.0", "if best { 2.0 } else { w }"]
    );
    let scaled = "Points::measured(s * 0.08); Points::measured(rect.width().min(h2) / 2.0);";
    assert!(typed_in_lengths(scaled).is_empty());
}

/// A drawn length is a theme step or a measurement (I16), so
/// `Points::measured` is never handed a number typed at the call.
#[test]
fn drawn_lengths_are_theme_steps_not_typed_in_numbers() {
    let root = crates_dir();
    for path in rust_files_under(&root.join("sqyre-ui/src")) {
        let rel = relative_path(&root, &path);
        let content = std::fs::read_to_string(&path).expect("source file");
        let typed = typed_in_lengths(&content);
        assert!(
            typed.is_empty(),
            "{rel}: use a sqyre-theme step or Points::ZERO, not {typed:?}"
        );
    }
}

/// The paths the clippy config `text` bans.
fn ban_paths(text: &str) -> Vec<String> {
    bans(text).iter().filter_map(|ban| ban_path(ban)).collect()
}

/// Clippy reads only the nearest `clippy.toml`, so a crate's own file
/// replaces the root one and must repeat its bans.
#[test]
fn every_crate_clippy_config_repeats_the_root_bans() {
    let root_text =
        std::fs::read_to_string(workspace_root().join("clippy.toml")).expect("root clippy.toml");
    let root_paths = ban_paths(&root_text);
    assert!(!root_paths.is_empty(), "no bans read from root clippy.toml");

    let mut checked = 0;
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(crates_dir()).expect("read crates directory") {
        let config = entry
            .expect("crates directory entry")
            .path()
            .join("clippy.toml");
        if !config.exists() {
            continue;
        }
        checked += 1;
        let paths = ban_paths(&std::fs::read_to_string(&config).expect("crate clippy.toml"));
        let rel = relative_path(&workspace_root(), &config);
        missing.extend(
            root_paths
                .iter()
                .filter(|path| !paths.contains(path))
                .map(|path| format!("{rel} lacks root ban {path}")),
        );
    }
    assert!(checked > 0, "no crate clippy.toml found");
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}

#[test]
fn theme_clippy_config_widens_egui_bans() {
    let theme_path = crates_dir().join("sqyre-theme/clippy.toml");
    let theme_text = std::fs::read_to_string(&theme_path).expect("crates/sqyre-theme/clippy.toml");
    let theme_paths = ban_paths(&theme_text);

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
        "std::env::var",
        "std::env::var_os",
        "std::env::vars",
        "std::env::vars_os",
    ] {
        assert!(
            theme_paths.iter().any(|path| path == builder),
            "crates/sqyre-theme/clippy.toml lacks `{builder}`"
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
            theme_paths.iter().any(|path| path.starts_with(builder)),
            "crates/sqyre-theme/clippy.toml lacks raw builder bans for `{builder}`"
        );
    }
}

#[test]
fn sqyre_app_repeats_theme_bans_and_adds_thread_spawn_bans() {
    let theme_text = std::fs::read_to_string(crates_dir().join("sqyre-theme/clippy.toml"))
        .expect("crates/sqyre-theme/clippy.toml");
    let app_text = std::fs::read_to_string(crates_dir().join("sqyre-app/clippy.toml"))
        .expect("sqyre-app/clippy.toml");

    let app_bans = bans(&app_text);
    let missing = bans(&theme_text)
        .into_iter()
        .filter(|ban| !app_bans.contains(ban))
        .collect::<Vec<_>>();
    assert!(
        missing.is_empty(),
        "app clippy.toml lacks base bans {missing:#?}"
    );

    let app_paths = ban_paths(&app_text);
    for required in ["std::thread::spawn", "std::thread::Builder::spawn"] {
        assert!(
            app_paths.iter().any(|path| path == required),
            "app clippy.toml lacks `{required}`"
        );
    }
}

/// The files of `sqyre-app` that see the whole app: what starts it, and the
/// steps that span its areas.
const SQYRE_APP_COORDINATORS: &[&str] = &[
    "capture.rs",
    "confirms.rs",
    "forms.rs",
    "launch.rs",
    "lib.rs",
    "main.rs",
    "preview_outline.rs",
    "surfaces.rs",
    "unsaved.rs",
];

/// An area that could name `SqyreApp` could reach every other area through
/// it. Tests may: they drive the whole app.
#[test]
fn only_the_coordinators_of_sqyre_app_name_it() {
    let root = crates_dir().join("sqyre-app/src");
    let is_test = |rel: &str| {
        rel == "test_support.rs" || rel.ends_with("tests.rs") || rel.starts_with("tests/")
    };
    let naming: Vec<String> = rust_files_under(&root)
        .iter()
        .map(|path| (relative_path(&root, path), path))
        .filter(|(rel, _)| !is_test(rel))
        .filter(|(_, path)| {
            let content = std::fs::read_to_string(path).expect("source file");
            content.contains("SqyreApp")
        })
        .map(|(rel, _)| rel)
        .collect();
    assert_eq!(
        naming, SQYRE_APP_COORDINATORS,
        "an area takes `Core` or its parts, and returns `Request`s for the rest"
    );
}

#[test]
fn sqyre_app_itself_names_no_egui() {
    let app = core_packages()
        .into_iter()
        .find(|package| package_name(package) == "sqyre-app")
        .expect("sqyre-app package");

    let deps = package_dependencies(&app);
    assert!(!deps.iter().any(|dep| dep == "egui"));
}
