//! In-memory placeholder icons that tests register in place of PNG files.
//!
//! Production builds leave this store empty.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Clone)]
pub(crate) struct DemoRgba {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

fn store() -> &'static Mutex<HashMap<PathBuf, DemoRgba>> {
    static STORE: OnceLock<Mutex<HashMap<PathBuf, DemoRgba>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn item_index() -> &'static Mutex<HashMap<String, Vec<PathBuf>>> {
    static INDEX: OnceLock<Mutex<HashMap<String, Vec<PathBuf>>>> = OnceLock::new();
    INDEX.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Serializes tests that mutate the global demo-icon store.
#[cfg(test)]
fn test_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// Run `f` while holding the demo-icon store lock (tests that seed / clear).
#[cfg(test)]
pub(crate) fn with_exclusive<R>(f: impl FnOnce() -> R) -> R {
    let _guard = test_lock().lock().unwrap_or_else(|e| e.into_inner());
    f()
}

/// Drop all registered placeholders.
#[cfg(test)]
pub(crate) fn clear() {
    store().lock().expect("demo icon store").clear();
    item_index().lock().expect("demo item index").clear();
}

#[cfg(test)]
pub(crate) fn item_variant_path(program: &str, item: &str, variant: &str) -> PathBuf {
    let dir = sqyre_persist::images_path().join("icons").join(program);
    if variant.is_empty() {
        dir.join(format!("{item}.png"))
    } else {
        dir.join(format!("{item}~{variant}.png"))
    }
}

#[cfg(test)]
fn push_item_path(target: String, path: PathBuf) {
    let mut index = item_index().lock().expect("demo item index");
    let entry = index.entry(target).or_default();
    if !entry.contains(&path) {
        entry.push(path);
    }
}

/// Register a solid `width`×`height` placeholder (tests that need non-square variants).
#[cfg(test)]
pub(crate) fn register_item_variant_solid(
    program: &str,
    item: &str,
    variant: &str,
    width: u32,
    height: u32,
    rgba: [u8; 4],
) {
    let path = item_variant_path(program, item, variant);
    let target = format!("{program}~{item}");
    let px = (width.max(1) * height.max(1)) as usize;
    let mut pixels = Vec::with_capacity(px * 4);
    for _ in 0..px {
        pixels.extend_from_slice(&rgba);
    }
    push_item_path(target, path.clone());
    store().lock().expect("demo icon store").insert(
        path,
        DemoRgba {
            rgba: pixels,
            width: width.max(1),
            height: height.max(1),
        },
    );
}

/// All demo variant paths for `program~item` (primary first).
pub(crate) fn variant_paths_for_target(target: &str) -> Vec<PathBuf> {
    item_index()
        .lock()
        .expect("demo item index")
        .get(target)
        .cloned()
        .unwrap_or_default()
}

/// Disk paths plus any in-memory demo variants for `target`.
pub(crate) fn merged_variant_paths(
    catalog: sqyre_persist::CatalogView<'_>,
    target: &str,
) -> Vec<PathBuf> {
    let mut paths = catalog.variant_paths(target);
    for p in variant_paths_for_target(target) {
        if !paths.contains(&p) {
            paths.push(p);
        }
    }
    paths.sort();
    paths
}

pub(crate) fn get(path: &Path) -> Option<DemoRgba> {
    store().lock().expect("demo icon store").get(path).cloned()
}

pub(crate) fn contains(path: &Path) -> bool {
    store().lock().expect("demo icon store").contains_key(path)
}
