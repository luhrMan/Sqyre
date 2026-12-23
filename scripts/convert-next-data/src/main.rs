//! One-time converter for parity gate 3 (`structure/README.md`): rewrites
//! the pre-rewrite entries still sitting broken in a `sqyre` data
//! folder's `db.yaml` into the new wire format, so the owner's copied data
//! loads with no broken entries left. The deferred converter of the README
//! ("it could only ship beside the last release before the switch-over"),
//! as a standalone script crate: not a workspace member, not shipped.
//! Delete this directory once the switch-over has landed.
//!
//! Why a script and not the YAML Builder: the Builder repairs one macro at
//! a time and has no program surface at all; the copied data holds dozens
//! of old-form entries whose changes are mechanical (names move from the
//! entry value to its key, `gridsize` splits into `rows`/`cols`, the old
//! `key`/`click`/`while` actions become `press`/`loop`, and so on).
//!
//! Usage:
//!   cargo run --quiet --manifest-path scripts/convert-next-data/Cargo.toml \
//!       [--dry-run] [--output <file>] [<db.yaml>]
//!
//! `<db.yaml>` defaults to `~/.sqyre/db.yaml`. Without `--output` the
//! file is rewritten in place beside a `db.yaml.bak-<timestamp>` backup.
//! Nothing is written unless the converted document loads through
//! `sqyre_persist::Library` with zero broken entries; unhandled old
//! shapes abort with a list instead of guessing.
//!
//! Transforms (each is identity on already-new entries, so re-running is
//! safe):
//! - macros/programs/points/search areas/items/masks/atlases: drop the
//!   in-value `name:` (the mapping key is the name in the new format).
//! - items: `gridsize: [cols, rows]` becomes `rows:`/`cols:` (each omitted
//!   when 1, the new default); `stackmax: 0` (the old "unset" sentinel) is
//!   omitted, as the new `StackSize` defaults to 1 with no sentinel.
//! - atlases: a member `{name, kind: point|search_area}` becomes
//!   `{point: name}` / `{searcharea: name}`.
//! - collections: folded into search areas. A collection's `rows`/`cols`
//!   move onto the search area it names, in every resolution that has it;
//!   an atlas's `collections`/`disabled` names become `searcharea` members.
//! - overlay buttons: snake_case keys (`corner_radius`, `icon_color`, ...)
//!   take their new wire names (`cornerradius`, `iconcolor`, ...).
//! - macro `variables`: a list of `{name, ...}` becomes a mapping keyed by
//!   name.
//! - actions: `key` and `click` become `press` (same `key:`/`button:` +
//!   `state:` fields); `while` becomes `loop` (`match: all` dropped, the
//!   new default); `passthrough` is dropped everywhere (the flag was
//!   removed from the new tree, owner 2026-12-15); a Navigate Select's
//!   flattened `selectdevice`/`selectbutton`/`selectkey`/`selectpressmode`
//!   becomes the nested `select:` press (`click` -> tap, omitted).

use serde_yaml::{Mapping, Value};
use sqyre_persist::{DataDir, EntryError, Library};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Default)]
struct Report {
    counts: BTreeMap<&'static str, usize>,
    errors: Vec<String>,
    warnings: Vec<String>,
}

impl Report {
    fn bump(&mut self, what: &'static str) {
        *self.counts.entry(what).or_default() += 1;
    }
    fn error(&mut self, message: String) {
        self.errors.push(message);
    }
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("convert-next-data: {message}");
            std::process::ExitCode::from(2)
        }
    }
}

struct Args {
    input: PathBuf,
    output: Option<PathBuf>,
    dry_run: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut dry_run = false;
    let mut rest = std::env::args().skip(1).peekable();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            "--output" => {
                let value = rest.next().ok_or("--output needs a file")?;
                output = Some(PathBuf::from(value));
            }
            "-h" | "--help" => {
                return Err(
                    "usage: convert-next-data [--dry-run] [--output <file>] [<db.yaml>]".into(),
                );
            }
            other if other.starts_with('-') => return Err(format!("unknown flag {other}")),
            other => {
                if input.is_some() {
                    return Err(format!("unexpected extra argument {other}"));
                }
                input = Some(PathBuf::from(other));
            }
        }
    }
    let input = match input {
        Some(path) => path,
        None => {
            let home = std::env::var_os("HOME").ok_or("HOME is not set; pass the db.yaml path")?;
            PathBuf::from(home).join(".sqyre/db.yaml")
        }
    };
    Ok(Args {
        input,
        output,
        dry_run,
    })
}

fn run() -> Result<std::process::ExitCode, String> {
    let args = parse_args()?;
    let text = std::fs::read_to_string(&args.input)
        .map_err(|e| format!("read {}: {e}", args.input.display()))?;
    let mut doc: Value =
        serde_yaml::from_str(&text).map_err(|e| format!("parse {}: {e}", args.input.display()))?;
    let top = doc
        .as_mapping_mut()
        .ok_or_else(|| format!("{}: top level is not a mapping", args.input.display()))?;
    for key in top.keys() {
        match key.as_str() {
            Some("macros") | Some("programs") => {}
            other => {
                return Err(format!(
                    "unexpected top-level key {other:?}; refusing to guess at this file"
                ));
            }
        }
    }
    if !top.contains_key("macros") {
        top.insert(
            Value::String("macros".into()),
            Value::Mapping(Mapping::new()),
        );
    }
    if !top.contains_key("programs") {
        top.insert(
            Value::String("programs".into()),
            Value::Mapping(Mapping::new()),
        );
    }

    let mut report = Report::default();
    convert_section(&mut doc, "macros", true, &mut report);
    convert_section(&mut doc, "programs", false, &mut report);
    if !report.errors.is_empty() {
        for error in &report.errors {
            println!("UNHANDLED: {error}");
        }
        println!(
            "convert-next-data: {} unhandled shape(s); nothing written",
            report.errors.len()
        );
        return Ok(std::process::ExitCode::from(1));
    }

    let converted =
        serde_yaml::to_string(&doc).map_err(|e| format!("encode converted document: {e}"))?;
    let (broken, unrunnable) = verify(&converted)?;
    for warning in &report.warnings {
        println!("WARNING: {warning}");
    }
    for (what, count) in &report.counts {
        println!("{what}: {count}");
    }
    if !broken.is_empty() {
        for line in &broken {
            println!("STILL BROKEN: {line}");
        }
        println!(
            "convert-next-data: {} broken entr{} left after conversion; nothing written",
            broken.len(),
            if broken.len() == 1 { "y" } else { "ies" }
        );
        return Ok(std::process::ExitCode::from(1));
    }
    for line in &unrunnable {
        println!("note: loads but does not run yet (fix in the app): {line}");
    }
    if args.dry_run {
        println!(
            "convert-next-data: dry run - {} converts cleanly, nothing written",
            args.input.display()
        );
        return Ok(std::process::ExitCode::SUCCESS);
    }
    let target = match &args.output {
        Some(path) => path.clone(),
        None => {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let backup = PathBuf::from(format!("{}.bak-{stamp}", args.input.display()));
            std::fs::copy(&args.input, &backup)
                .map_err(|e| format!("backup {}: {e}", backup.display()))?;
            println!("backup: {}", backup.display());
            args.input.clone()
        }
    };
    std::fs::write(&target, converted).map_err(|e| format!("write {}: {e}", target.display()))?;
    println!("convert-next-data: wrote {}", target.display());
    Ok(std::process::ExitCode::SUCCESS)
}

/// Load `converted` through the real library door in a scratch folder and
/// report what is still broken or unrunnable. Err is a load failure of the
/// document as a whole, which the caller also treats as "write nothing".
fn verify(converted: &str) -> Result<(Vec<String>, Vec<String>), String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let dir = std::env::temp_dir().join(format!(
        "sqyre-convert-next-data-{}-{stamp}",
        std::process::id()
    ));
    let finish = |result: Result<(Vec<String>, Vec<String>), String>| {
        let _ = std::fs::remove_dir_all(&dir);
        result
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("scratch dir {}: {e}", dir.display()))?;
    if let Err(e) = std::fs::write(dir.join("db.yaml"), converted) {
        return finish(Err(format!("scratch db.yaml: {e}")));
    }
    let library = match Library::load(&DataDir::at(dir.clone())) {
        Ok(library) => library,
        Err(e) => return finish(Err(format!("converted document does not load: {e}"))),
    };
    let mut broken = Vec::new();
    let mut describe = |kind: &str, name: &str, error: &EntryError| match error {
        EntryError::Schema(schema) => {
            for problem in &schema.errors {
                broken.push(format!("{kind} {name}: {problem}"));
            }
        }
        other => broken.push(format!("{kind} {name}: {other}")),
    };
    for entry in library.broken_macros() {
        describe("macro", &entry.name().to_string(), entry.error());
    }
    for entry in library.broken_programs() {
        describe("program", &entry.name().to_string(), entry.error());
    }
    let unrunnable: Vec<String> = library
        .unrunnable()
        .map(|(name, error)| format!("macro {name}: {error}"))
        .collect();
    finish(Ok((broken, unrunnable)))
}

fn convert_section(doc: &mut Value, section: &str, is_macro: bool, report: &mut Report) {
    let Some(entries) = doc
        .as_mapping_mut()
        .and_then(|top| top.get_mut(section))
        .and_then(Value::as_mapping_mut)
    else {
        report.error(format!("{section}: not a mapping"));
        return;
    };
    for (key, value) in entries.iter_mut() {
        let Some(name) = key.as_str().map(str::to_owned) else {
            report.error(format!("{section}: non-text entry key {key:?}"));
            continue;
        };
        let Some(entry) = value.as_mapping_mut() else {
            report.error(format!("{section}/{name}: entry is not a mapping"));
            continue;
        };
        drop_name(entry, &name, &format!("{section}/{name}"), report);
        if is_macro {
            convert_variables(entry, &name, report);
            transform_actions(value, &format!("macros/{name}"), report);
        } else {
            convert_program(entry, &name, report);
        }
    }
}

/// The new format names an entry by its mapping key; the old format also
/// wrote `name:` inside the value. Drop it, noting a spelling mismatch
/// (the key wins, as it is the identity the library already reports).
fn drop_name(map: &mut Mapping, key_name: &str, path: &str, report: &mut Report) {
    if let Some(old) = map.remove("name") {
        report.bump("dropped in-value name:");
        match old.as_str() {
            Some(spelled) if spelled != key_name => report.warnings.push(format!(
                "{path}: in-value name {spelled:?} differs from its key {key_name:?}; key kept"
            )),
            Some(_) => {}
            None => report
                .warnings
                .push(format!("{path}: in-value name was not text; dropped")),
        }
    }
}

fn convert_variables(macro_map: &mut Mapping, macro_name: &str, report: &mut Report) {
    let Some(variables) = macro_map.get_mut("variables") else {
        return;
    };
    match variables {
        Value::Mapping(_) => {}
        Value::Sequence(list) => {
            let mut converted = Mapping::new();
            for item in list.iter_mut() {
                let Some(item_map) = item.as_mapping_mut() else {
                    report.error(format!(
                        "macros/{macro_name}/variables: entry is not a mapping"
                    ));
                    continue;
                };
                let var_name = item_map.remove("name");
                let Some(var_name) = var_name.and_then(|v| v.as_str().map(str::to_owned)) else {
                    report.error(format!(
                        "macros/{macro_name}/variables: entry without a text name"
                    ));
                    continue;
                };
                if converted.contains_key(&var_name) {
                    report.error(format!(
                        "macros/{macro_name}/variables: duplicate variable {var_name:?}"
                    ));
                    continue;
                }
                converted.insert(
                    Value::String(var_name),
                    Value::Mapping(std::mem::take(item_map)),
                );
                report.bump("variables: list entry converted to mapping");
            }
            *variables = Value::Mapping(converted);
        }
        other => report.error(format!(
            "macros/{macro_name}/variables: unexpected shape {}",
            kind_of(other)
        )),
    }
}

fn convert_program(entry: &mut Mapping, program: &str, report: &mut Report) {
    convert_items(entry, program, report);
    convert_coordinates(entry, program, report);
    let areas = convert_collections(entry, program, report);
    convert_named_section(entry, "masks", program, report);
    convert_atlases(entry, program, &areas, report);
    convert_overlay_buttons(entry, program, report);
}

fn convert_named_section(map: &mut Mapping, section: &str, program: &str, report: &mut Report) {
    let Some(section_map) = map.get_mut(section).and_then(Value::as_mapping_mut) else {
        return;
    };
    for (key, value) in section_map.iter_mut() {
        let path = format!(
            "programs/{program}/{section}/{}",
            key.as_str().unwrap_or("?")
        );
        match value.as_mapping_mut() {
            Some(inner) => drop_name(inner, key.as_str().unwrap_or_default(), &path, report),
            None => report.error(format!("{path}: entry is not a mapping")),
        }
    }
}

fn convert_items(entry: &mut Mapping, program: &str, report: &mut Report) {
    let Some(items) = entry.get_mut("items").and_then(Value::as_mapping_mut) else {
        return;
    };
    for (key, value) in items.iter_mut() {
        let item_name = key.as_str().unwrap_or_default();
        let path = format!("programs/{program}/items/{item_name}");
        let Some(item) = value.as_mapping_mut() else {
            report.error(format!("{path}: entry is not a mapping"));
            continue;
        };
        drop_name(item, item_name, &path, report);
        if let Some(gridsize) = item.remove("gridsize") {
            match &gridsize {
                Value::Sequence(parts) if parts.len() == 2 => {
                    let cols = parts[0].as_u64();
                    let rows = parts[1].as_u64();
                    match (cols, rows) {
                        (Some(cols), Some(rows)) if cols >= 1 && rows >= 1 => {
                            if rows != 1 {
                                item.insert(
                                    Value::String("rows".into()),
                                    Value::Number(rows.into()),
                                );
                            }
                            if cols != 1 {
                                item.insert(
                                    Value::String("cols".into()),
                                    Value::Number(cols.into()),
                                );
                            }
                            report.bump("items: gridsize [cols, rows] split into rows/cols");
                        }
                        _ => report.error(format!(
                            "{path}: gridsize {gridsize:?} is not two whole numbers from 1"
                        )),
                    }
                }
                other => report.error(format!(
                    "{path}: gridsize is {}, expected [cols, rows]",
                    kind_of(other)
                )),
            }
        }
        if let Some(stackmax) = item.get("stackmax") {
            match stackmax.as_i64() {
                Some(0) => {
                    item.remove("stackmax");
                    report.bump("items: stackmax 0 (old unset sentinel) omitted");
                }
                Some(n) if n >= 1 => {}
                other => report.error(format!(
                    "{path}: stackmax {other:?} is not 0 or a whole number from 1"
                )),
            }
        }
    }
}

fn convert_coordinates(entry: &mut Mapping, program: &str, report: &mut Report) {
    let Some(buckets) = entry.get_mut("coordinates").and_then(Value::as_mapping_mut) else {
        return;
    };
    for (bucket, value) in buckets.iter_mut() {
        let bucket_name = bucket.as_str().unwrap_or_default();
        let Some(bucket_map) = value.as_mapping_mut() else {
            report.error(format!(
                "programs/{program}/coordinates/{bucket_name}: not a mapping"
            ));
            continue;
        };
        for section in ["points", "searchareas"] {
            let Some(section_map) = bucket_map.get_mut(section).and_then(Value::as_mapping_mut)
            else {
                continue;
            };
            for (key, inner) in section_map.iter_mut() {
                let path = format!(
                    "programs/{program}/coordinates/{bucket_name}/{section}/{}",
                    key.as_str().unwrap_or("?")
                );
                match inner.as_mapping_mut() {
                    Some(inner) => {
                        drop_name(inner, key.as_str().unwrap_or_default(), &path, report)
                    }
                    None => report.error(format!("{path}: entry is not a mapping")),
                }
            }
        }
    }
}

/// Old collections were a grid over a search area; the grid is now the
/// search area's own `rows`/`cols`. Moves each grid onto its search area
/// and returns collection name -> search area name for the atlases.
fn convert_collections(
    entry: &mut Mapping,
    program: &str,
    report: &mut Report,
) -> BTreeMap<String, String> {
    let mut areas = BTreeMap::new();
    let Some(collections) = entry.remove("collections") else {
        return areas;
    };
    let Value::Mapping(collections) = collections else {
        report.error(format!("programs/{program}/collections: not a mapping"));
        return areas;
    };
    for (key, value) in collections {
        let name = key.as_str().unwrap_or_default().to_owned();
        let path = format!("programs/{program}/collections/{name}");
        let Value::Mapping(mut collection) = value else {
            report.error(format!("{path}: entry is not a mapping"));
            continue;
        };
        drop_name(&mut collection, &name, &path, report);
        let Some(area) = collection
            .remove("searcharea")
            .and_then(|v| v.as_str().map(str::to_owned))
        else {
            report.error(format!("{path}: names no search area"));
            continue;
        };
        let grid: Vec<(&str, Value)> = ["rows", "cols"]
            .into_iter()
            .filter_map(|side| collection.remove(side).map(|size| (side, size)))
            .collect();
        if !collection.is_empty() {
            report.error(format!("{path}: unhandled keys in {collection:?}"));
            continue;
        }
        let mut found = false;
        let buckets = entry.get_mut("coordinates").and_then(Value::as_mapping_mut);
        for (_, bucket) in buckets.into_iter().flat_map(|b| b.iter_mut()) {
            let Some(target) = bucket
                .get_mut("searchareas")
                .and_then(|areas| areas.get_mut(area.as_str()))
                .and_then(Value::as_mapping_mut)
            else {
                continue;
            };
            found = true;
            for (side, size) in &grid {
                match target.get(*side) {
                    Some(old) if old != size => report.error(format!(
                        "{path}: search area {area:?} already has {side} {old:?}, not {size:?}"
                    )),
                    _ => {
                        target.insert(Value::String((*side).into()), size.clone());
                    }
                }
            }
        }
        if !found {
            report.error(format!("{path}: search area {area:?} does not exist"));
            continue;
        }
        report.bump("collections: grid moved onto its search area");
        areas.insert(name, area);
    }
    areas
}

/// An atlas's old `collections` (and `disabled`) name lists become members.
fn convert_atlas_collections(
    atlas: &mut Mapping,
    areas: &BTreeMap<String, String>,
    path: &str,
    report: &mut Report,
) {
    let mut names = |key: &str| -> Vec<String> {
        match atlas.remove(key) {
            None => Vec::new(),
            Some(Value::Sequence(list)) if list.iter().all(|v| v.as_str().is_some()) => list
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
            Some(other) => {
                report.error(format!(
                    "{path}/{key}: unexpected shape {}",
                    kind_of(&other)
                ));
                Vec::new()
            }
        }
    };
    let collections = names("collections");
    let disabled = names("disabled");
    if collections.is_empty() {
        return;
    }
    if atlas.contains_key("members") {
        report.error(format!("{path}: has both collections and members"));
        return;
    }
    let mut members = Vec::new();
    for name in collections {
        let Some(area) = areas.get(&name) else {
            report.error(format!("{path}: collection {name:?} does not exist"));
            continue;
        };
        let mut member = Mapping::new();
        member.insert("searcharea".into(), area.as_str().into());
        if disabled.contains(&name) {
            member.insert("enabled".into(), false.into());
        }
        members.push(Value::Mapping(member));
        report.bump("atlases: collection rewritten as a search area member");
    }
    atlas.insert("members".into(), Value::Sequence(members));
}

fn convert_atlases(
    entry: &mut Mapping,
    program: &str,
    areas: &BTreeMap<String, String>,
    report: &mut Report,
) {
    let Some(atlases) = entry.get_mut("atlases").and_then(Value::as_mapping_mut) else {
        return;
    };
    for (key, value) in atlases.iter_mut() {
        let atlas_name = key.as_str().unwrap_or_default();
        let path = format!("programs/{program}/atlases/{atlas_name}");
        let Some(atlas) = value.as_mapping_mut() else {
            report.error(format!("{path}: entry is not a mapping"));
            continue;
        };
        drop_name(atlas, atlas_name, &path, report);
        convert_atlas_collections(atlas, areas, &path, report);
        let Some(members) = atlas.get_mut("members").and_then(Value::as_sequence_mut) else {
            continue;
        };
        for (index, member) in members.iter_mut().enumerate() {
            let member_path = format!("{path}/members/{index}");
            let Some(member_map) = member.as_mapping_mut() else {
                report.error(format!("{member_path}: member is not a mapping"));
                continue;
            };
            if member_map.contains_key("point") || member_map.contains_key("searcharea") {
                continue;
            }
            let Some(member_name) = member_map.remove("name") else {
                report.error(format!("{member_path}: member without a name"));
                continue;
            };
            let kind = member_map
                .remove("kind")
                .and_then(|v| v.as_str().map(str::to_owned));
            let new_key = match kind.as_deref() {
                Some("point") => "point",
                Some("search_area") | Some("searcharea") => "searcharea",
                other => {
                    report.error(format!(
                        "{member_path}: unhandled member kind {other:?}; owner decision needed"
                    ));
                    continue;
                }
            };
            member_map.insert(Value::String(new_key.into()), member_name);
            report.bump("atlases: member {name, kind} rewritten as one-of field");
        }
    }
}

/// Old overlay buttons wrote their colour/geometry fields snake_case; the
/// new wire names drop the underscore. Renamed only when the new key is
/// absent, so an already-new button is untouched.
fn convert_overlay_buttons(entry: &mut Mapping, program: &str, report: &mut Report) {
    const RENAMES: [(&str, &str); 9] = [
        ("corner_radius", "cornerradius"),
        ("border_width", "borderwidth"),
        ("border_color", "bordercolor"),
        ("border_alpha", "borderalpha"),
        ("bg_color", "bgcolor"),
        ("bg_alpha", "bgalpha"),
        ("icon_color", "iconcolor"),
        ("icon_alpha", "iconalpha"),
        ("icon_hover_color", "iconhovercolor"),
    ];
    let Some(buttons) = entry
        .get_mut("overlaybuttons")
        .and_then(Value::as_mapping_mut)
    else {
        return;
    };
    for (key, value) in buttons.iter_mut() {
        let path = format!(
            "programs/{program}/overlaybuttons/{}",
            key.as_str().unwrap_or("?")
        );
        let Some(button) = value.as_mapping_mut() else {
            report.error(format!("{path}: entry is not a mapping"));
            continue;
        };
        for (old, new) in RENAMES {
            if button.contains_key(new) {
                continue;
            }
            if let Some(v) = button.remove(old) {
                button.insert(Value::String(new.into()), v);
                report.bump("overlaybuttons: snake_case key renamed");
            }
        }
    }
}

/// Recursive action-tree rewrite. Walks every mapping in the macro entry;
/// only the exact old action shapes below change, everything else (already
/// new `press`/`loop` actions included) passes through untouched.
fn transform_actions(value: &mut Value, path: &str, report: &mut Report) {
    match value {
        Value::Mapping(map) => {
            if map.remove("passthrough").is_some() {
                report.bump("actions: passthrough dropped");
            }
            let ty = map.get("type").and_then(Value::as_str).map(str::to_owned);
            match ty.as_deref() {
                Some("key") => {
                    map.insert(Value::String("type".into()), Value::String("press".into()));
                    report.bump("actions: key -> press");
                }
                Some("click") => {
                    let scroll = map
                        .get("button")
                        .and_then(Value::as_str)
                        .is_some_and(|b| b == "scroll");
                    if scroll {
                        report.error(format!(
                            "{path}: click with button scroll has no new-tree direction; owner decision needed"
                        ));
                    } else {
                        map.insert(Value::String("type".into()), Value::String("press".into()));
                        report.bump("actions: click -> press");
                    }
                }
                Some("while") => {
                    map.insert(Value::String("type".into()), Value::String("loop".into()));
                    let all = map
                        .get("match")
                        .and_then(Value::as_str)
                        .is_some_and(|m| m == "all");
                    if all {
                        map.remove("match");
                    }
                    report.bump("actions: while -> loop");
                }
                Some("navigateselect") => {
                    convert_nav_select(map, path, report);
                }
                _ => {}
            }
            for (key, inner) in map.iter_mut() {
                let child = format!("{path}/{}", key.as_str().unwrap_or("?"));
                transform_actions(inner, &child, report);
            }
        }
        Value::Sequence(list) => {
            for (index, inner) in list.iter_mut().enumerate() {
                transform_actions(inner, &format!("{path}/{index}"), report);
            }
        }
        _ => {}
    }
}

fn convert_nav_select(map: &mut Mapping, path: &str, report: &mut Report) {
    let has_old = map.contains_key("selectdevice")
        || map.contains_key("selectbutton")
        || map.contains_key("selectkey")
        || map.contains_key("selectpressmode");
    if !has_old {
        return; // already the nested `select:` press, or none written
    }
    let device = map
        .remove("selectdevice")
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "mouse".into());
    let button = map
        .remove("selectbutton")
        .and_then(|v| v.as_str().map(str::to_owned));
    let key = map
        .remove("selectkey")
        .and_then(|v| v.as_str().map(str::to_owned));
    let mode = map
        .remove("selectpressmode")
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "click".into());
    let state = match mode.as_str() {
        "click" | "tap" => None,
        "down" => Some("down"),
        "up" => Some("up"),
        other => {
            report.error(format!(
                "{path}: selectpressmode {other:?} has no PressState; owner decision needed"
            ));
            return;
        }
    };
    let mut select = Mapping::new();
    match device.as_str() {
        "keyboard" => match key {
            Some(k) => {
                select.insert(Value::String("key".into()), Value::String(k));
            }
            None => {
                report.error(format!(
                    "{path}: navigateselect is keyboard without a selectkey"
                ));
                return;
            }
        },
        "mouse" => {
            select.insert(
                Value::String("button".into()),
                Value::String(button.unwrap_or_else(|| "left".into())),
            );
        }
        other => {
            report.error(format!("{path}: selectdevice {other:?} is unhandled"));
            return;
        }
    }
    if let Some(state) = state {
        select.insert(Value::String("state".into()), Value::String(state.into()));
    }
    map.insert(Value::String("select".into()), Value::Mapping(select));
    report.bump("actions: navigateselect flattened select* -> nested select press");
}

fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Sequence(_) => "a sequence",
        Value::Mapping(_) => "a mapping",
        Value::Tagged(_) => "a tagged value",
    }
}
