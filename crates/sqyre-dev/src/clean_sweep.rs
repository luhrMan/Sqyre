//! `make clean-sweep`: deletes superseded builds of the workspace's own crates.
//!
//! Cargo rebuilds an edited crate in place, but starts another copy of every
//! `sqyre-*` crate whenever a dependency's version or features change, and never
//! deletes the old one. Of each unit (same crate, target, features, profile and
//! flags) this keeps the copy compiled last and whatever that was built against.
//! How old a copy is does not matter, only that a newer one replaced it. A
//! deleted copy's incremental cache goes with it.
//! Dependencies are left alone.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;

#[derive(Debug, thiserror::Error)]
#[error("cannot {action} {}", path.display())]
pub(crate) struct SweepError {
    action: &'static str,
    path: PathBuf,
    #[source]
    source: io::Error,
}

/// Deletes what is superseded in each target directory, or only lists it.
pub(crate) fn run(targets: &[&str], dry_run: bool) -> Result<bool, SweepError> {
    for target in targets.iter().map(Path::new).filter(|dir| dir.is_dir()) {
        let old = superseded(target)?;
        if dry_run {
            for path in &old {
                println!("{}", path.display());
            }
        } else if !old.is_empty() {
            for path in &old {
                delete(path)?;
            }
            println!(
                "{}: removed {} superseded builds",
                target.display(),
                old.len()
            );
        }
    }
    Ok(true)
}

/// Another build may delete the same directory first.
fn delete(path: &Path) -> Result<(), SweepError> {
    match std::fs::remove_dir_all(path) {
        Err(source) if source.kind() != io::ErrorKind::NotFound => Err(SweepError {
            action: "delete",
            path: path.to_path_buf(),
            source,
        }),
        Ok(()) | Err(_) => Ok(()),
    }
}

/// One copy of a unit: `<profile>/build/<crate>/<hash>/`.
#[derive(Debug, Default)]
struct Build {
    /// When its compilation last started.
    started: Option<SystemTime>,
    /// The crate as rustc names its incremental caches.
    crate_name: Option<String>,
    fingerprints: Vec<Fingerprint>,
}

/// One `fingerprint/<name>.json` of a build.
#[derive(Debug)]
struct Fingerprint {
    written: SystemTime,
    /// What units that depend on this one call it. A build that failed or is
    /// still running has none.
    hash: Option<u64>,
    /// The hashes of the units it was built against.
    deps: Vec<u64>,
    /// The same for every copy of one unit.
    identity: (String, String),
}

/// What a target directory holds, by path.
#[derive(Debug, Default)]
struct Builds {
    builds: HashMap<PathBuf, Build>,
    /// Incremental caches, and when each was last written.
    caches: HashMap<PathBuf, SystemTime>,
}

/// The builds and caches in `target` that nothing current needs, sorted.
fn superseded(target: &Path) -> Result<BTreeSet<PathBuf>, SweepError> {
    let mut found = Builds::default();
    read_dir(target, &mut found)?;
    let kept = kept(&found.builds);
    let dropped = |path: &PathBuf, build: &Build| {
        is_ours(path) && !build.fingerprints.is_empty() && !kept.contains(path)
    };

    // rustc names a cache after the crate only. Each copy has its own, written
    // as it compiles, so pair them off by time, newest first.
    let mut compiled: Vec<(&PathBuf, &Build, SystemTime)> = found
        .builds
        .iter()
        .filter(|(path, _)| is_ours(path))
        .filter_map(|(path, build)| Some((path, build, build.started?)))
        .collect();
    compiled.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.0.cmp(a.0)));
    let mut unowned: HashMap<(&Path, &str), Vec<(&PathBuf, SystemTime)>> = HashMap::new();
    for (path, modified) in &found.caches {
        if let Some(name) = cache_crate(path) {
            let caches = unowned.entry((up(path, 2), name)).or_default();
            caches.push((path, *modified));
        }
    }
    let mut in_use: HashSet<&PathBuf> = HashSet::new();
    for (path, build, started) in compiled {
        let Some(name) = &build.crate_name else {
            continue;
        };
        let Some(caches) = unowned.get_mut(&(up(path, 3), name.as_str())) else {
            continue;
        };
        let nearest = (0..caches.len()).min_by_key(|i| gap(caches[*i].1, started));
        if let Some(nearest) = nearest {
            let (cache, _) = caches.swap_remove(nearest);
            if !dropped(path, build) {
                in_use.insert(cache);
            }
        }
    }

    let builds = found.builds.iter();
    let builds = builds.filter_map(|(path, build)| dropped(path, build).then_some(path));
    let caches = found.caches.keys().filter(|path| !in_use.contains(path));
    Ok(builds.chain(caches).cloned().collect())
}

fn gap(a: SystemTime, b: SystemTime) -> Duration {
    a.duration_since(b)
        .unwrap_or_else(|earlier| earlier.duration())
}

/// The copy of each unit of ours that was compiled last, and everything it was
/// built against.
fn kept(builds: &HashMap<PathBuf, Build>) -> HashSet<&PathBuf> {
    let mut newest: HashMap<_, (SystemTime, &PathBuf)> = HashMap::new();
    // Across the whole target directory: a build for another target runs macros and
    // build scripts from the host's.
    let mut by_hash: HashMap<u64, Vec<&PathBuf>> = HashMap::new();
    for (path, build) in builds {
        for print in &build.fingerprints {
            if let Some(hash) = print.hash {
                by_hash.entry(hash).or_default().push(path);
            }
            if is_ours(path) {
                let unit = (up(path, 1), &print.identity);
                let started = build.started.unwrap_or(print.written);
                let copy = newest.entry(unit).or_insert((started, path));
                *copy = (*copy).max((started, path));
            }
        }
    }
    let mut queue: Vec<&PathBuf> = newest.into_values().map(|(_, path)| path).collect();
    let mut kept = HashSet::new();
    while let Some(path) = queue.pop() {
        if kept.insert(path) {
            let deps = builds[path]
                .fingerprints
                .iter()
                .flat_map(|print| &print.deps);
            for dep in deps {
                queue.extend(by_hash.get(dep).into_iter().flatten());
            }
        }
    }
    kept
}

/// The directory `levels` above `path`.
fn up(path: &Path, levels: usize) -> &Path {
    path.ancestors().nth(levels).unwrap_or(Path::new(""))
}

fn name(path: &Path) -> &str {
    path.file_name().and_then(OsStr::to_str).unwrap_or_default()
}

/// Whether the build at `path` is of a crate of this workspace.
fn is_ours(path: &Path) -> bool {
    name(up(path, 1)).starts_with("sqyre")
}

/// The crate an incremental cache, `<crate>-<id>`, belongs to.
fn cache_crate(path: &Path) -> Option<&str> {
    name(path).rsplit_once('-').map(|(name, _)| name)
}

fn read_dir(dir: &Path, found: &mut Builds) -> Result<(), SweepError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        // A build that runs meanwhile replaces directories.
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(source) => return Err(read_error(dir, source)),
    };
    for entry in entries {
        let entry = entry.map_err(|source| read_error(dir, source))?;
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|source| read_error(&path, source))?;
        if name(dir) == "incremental" {
            if cache_crate(&path).is_some() {
                if let Some(modified) = modified(&path)? {
                    found.caches.insert(path, modified);
                }
            }
        } else if kind.is_dir() {
            read_dir(&path, found)?;
        } else {
            read_file(&path, found)?;
        }
    }
    Ok(())
}

fn read_error(path: &Path, source: io::Error) -> SweepError {
    SweepError {
        action: "read",
        path: path.to_path_buf(),
        source,
    }
}

/// `None` when the file is gone.
fn existing<T>(path: &Path, result: io::Result<T>) -> Result<Option<T>, SweepError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(read_error(path, source)),
    }
}

fn modified(path: &Path) -> Result<Option<SystemTime>, SweepError> {
    let time = std::fs::symlink_metadata(path).and_then(|data| data.modified());
    existing(path, time)
}

/// Notes `path` if it is a file of `build/<crate>/<hash>/` that tells builds
/// apart.
fn read_file(path: &Path, found: &mut Builds) -> Result<(), SweepError> {
    let unit = up(path, 2);
    if name(up(unit, 2)) != "build" {
        return Ok(());
    }
    let file = name(path);
    match name(up(path, 1)) {
        "fingerprint" if file == "invoked.timestamp" => {
            let started = modified(path)?;
            found.builds.entry(unit.to_path_buf()).or_default().started = started;
        }
        "fingerprint" if file.ends_with(".json") => {
            if let Some(print) = read_fingerprint(path)? {
                let build = found.builds.entry(unit.to_path_buf()).or_default();
                build.fingerprints.push(print);
            }
        }
        "out" => {
            let hash_and_name = file
                .strip_suffix(".d")
                .and_then(|file| file.rsplit_once('-'));
            if let Some((name, hash)) = hash_and_name {
                if hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    let build = found.builds.entry(unit.to_path_buf()).or_default();
                    build.crate_name = Some(name.replace('-', "_"));
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// `None` when the file is gone or half written: a build is running, and a
/// build that cannot be read is never deleted.
fn read_fingerprint(path: &Path) -> Result<Option<Fingerprint>, SweepError> {
    let (Some(text), Some(written)) = (existing(path, std::fs::read(path))?, modified(path)?)
    else {
        return Ok(None);
    };
    let Ok(Value::Object(mut fields)) = serde_json::from_slice(&text) else {
        return Ok(None);
    };
    // `"deps":[[<package>,"<name>",<public>,<hash>],…]`
    let deps = match fields.remove("deps") {
        Some(Value::Array(deps)) => deps
            .iter()
            .filter_map(|dep| dep.as_array()?.last()?.as_u64())
            .collect(),
        Some(_) | None => Vec::new(),
    };
    // These differ between copies of one unit; `local` names the copy's own files.
    fields.remove("rustc");
    fields.remove("local");
    let hash_file = path.with_extension("");
    let hash = existing(&hash_file, std::fs::read(&hash_file))?;
    Ok(Some(Fingerprint {
        written,
        hash: hash.as_deref().and_then(parse_hash),
        deps,
        identity: (name(path).to_owned(), Value::Object(fields).to_string()),
    }))
}

/// Cargo stores a unit's hash as little-endian hex but names it in decimal in
/// the units that depend on it.
fn parse_hash(hex: &[u8]) -> Option<u64> {
    let hex = std::str::from_utf8(hex).ok()?.trim();
    (hex.len() == 16)
        .then(|| u64::from_str_radix(hex, 16).ok())
        .flatten()
        .map(u64::swap_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A target directory built up copy by copy.
    struct Target(tempfile::TempDir);

    impl Target {
        fn new() -> Self {
            Self(tempfile::tempdir().expect("temp dir"))
        }

        fn write(&self, path: &str, text: &str, minute: u64) {
            let path = self.0.path().join("debug").join(path);
            std::fs::create_dir_all(up(&path, 1)).expect("directory");
            std::fs::write(&path, text).expect("file");
            set_time(&path, minute);
        }

        /// The copy `hash` of `krate`, compiled at `minute` against `deps`.
        fn build(&self, krate: &str, hash: u64, minute: u64, features: &str, deps: &[u64]) {
            let lib = krate.replace('-', "_");
            let dir = format!("build/{krate}/{hash:016x}");
            let deps: Vec<String> = deps
                .iter()
                .map(|dep| format!(r#"[1,"dep",false,{dep}]"#))
                .collect();
            let json = format!(
                r#"{{"rustc":{minute},"features":"{features}","deps":[{}],"local":["{dir}"],"rustflags":[]}}"#,
                deps.join(",")
            );
            let print = format!("{dir}/fingerprint");
            self.write(&format!("{print}/lib-{lib}.json"), &json, minute);
            let hex = format!("{:016x}", hash.swap_bytes());
            self.write(&format!("{print}/lib-{lib}"), &hex, minute);
            self.write(&format!("{print}/invoked.timestamp"), "", minute);
            self.write(&format!("{dir}/out/{lib}-{hash:016x}.d"), "", minute);
        }

        /// An incremental cache of `krate` last written at `minute`. Unix only:
        /// elsewhere a directory cannot be opened to set its time.
        #[cfg(unix)]
        fn cache(&self, krate: &str, id: &str, minute: u64) {
            let dir = format!("incremental/{krate}-{id}");
            self.write(&format!("{dir}/s-1/dep-graph.bin"), "", minute);
            set_time(&self.0.path().join("debug").join(dir), minute);
        }

        /// The superseded paths, under `debug/`, sorted.
        fn superseded(&self) -> Vec<String> {
            let root = self.0.path().join("debug");
            superseded(self.0.path())
                .expect("target reads")
                .iter()
                .map(|path| {
                    let path = path.strip_prefix(&root).expect("under debug");
                    path.to_string_lossy().replace('\\', "/")
                })
                .collect()
        }
    }

    fn set_time(path: &Path, minute: u64) {
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + 60 * minute);
        std::fs::File::options()
            .read(true)
            .write(path.is_file())
            .open(path)
            .and_then(|file| file.set_modified(time))
            .expect("file time");
    }

    fn build_dir(krate: &str, hash: u64) -> String {
        format!("build/{krate}/{hash:016x}")
    }

    #[test]
    fn only_the_copy_of_a_unit_compiled_last_stays() {
        let target = Target::new();
        for (hash, minute) in [(1, 10), (2, 30), (3, 20)] {
            target.build("sqyre-a", hash, minute, "[]", &[]);
        }
        assert_eq!(
            target.superseded(),
            [build_dir("sqyre-a", 1), build_dir("sqyre-a", 3)]
        );
    }

    #[test]
    fn units_with_other_features_are_counted_apart() {
        let target = Target::new();
        target.build("sqyre-a", 1, 0, "[]", &[]);
        target.build("sqyre-a", 2, 10, "[x]", &[]);
        assert_eq!(target.superseded(), [""; 0]);
    }

    #[test]
    fn what_a_kept_copy_was_built_against_stays() {
        let target = Target::new();
        // Its hash needs all 64 bits, and reads differently from the other end.
        let old = 0xf123_4567_89ab_cd01;
        target.build("sqyre-a", old, 0, "[]", &[]);
        target.build("sqyre-a", 2, 5, "[]", &[]);
        target.build("sqyre-a", 3, 10, "[]", &[]);
        target.build("sqyre-b", 4, 20, "[]", &[old]);
        assert_eq!(target.superseded(), [build_dir("sqyre-a", 2)]);
    }

    #[test]
    fn what_a_build_for_another_target_uses_stays() {
        let target = Target::new();
        target.build("sqyre-b", 3, 30, "[]", &[1]);
        let root = target.0.path();
        std::fs::rename(root.join("debug"), root.join("other")).expect("rename");
        target.build("sqyre-a", 1, 0, "[]", &[]);
        target.build("sqyre-a", 2, 10, "[]", &[]);
        assert_eq!(target.superseded(), [""; 0]);
    }

    #[test]
    fn dependencies_are_left_alone() {
        let target = Target::new();
        for hash in 1..=4 {
            target.build("serde", hash, hash, "[]", &[]);
        }
        assert_eq!(target.superseded(), [""; 0]);
    }

    #[test]
    fn a_build_that_cannot_be_read_is_left_alone() {
        let target = Target::new();
        target.build("sqyre-a", 1, 10, "[]", &[]);
        target.write(
            "build/sqyre-a/0000000000000009/fingerprint/lib-sqyre_a.json",
            "{\"rustc\":1,",
            0,
        );
        assert_eq!(target.superseded(), [""; 0]);
    }

    #[cfg(unix)]
    #[test]
    fn a_dropped_copys_cache_goes_with_it() {
        let target = Target::new();
        for (hash, minute, id) in [(1, 0, "old"), (2, 10, "new")] {
            target.build("sqyre-a", hash, minute, "[]", &[]);
            target.cache("sqyre_a", id, minute);
        }
        assert_eq!(
            target.superseded(),
            [
                build_dir("sqyre-a", 1),
                "incremental/sqyre_a-old".to_owned()
            ]
        );
    }

    #[test]
    fn a_sweep_deletes_and_a_dry_run_does_not() {
        let target = Target::new();
        for hash in 1..=2 {
            target.build("sqyre-a", hash, hash, "[]", &[]);
        }
        let old = target.0.path().join("debug").join(build_dir("sqyre-a", 1));
        let dirs = [target.0.path().to_str().expect("UTF-8 path"), "gone"];
        run(&dirs, true).expect("dry run");
        assert!(old.is_dir());
        run(&dirs, false).expect("sweep");
        assert!(!old.exists());
        assert_eq!(target.superseded(), [""; 0]);
    }
}
