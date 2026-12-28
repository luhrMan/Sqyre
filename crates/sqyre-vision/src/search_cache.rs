//! Blurred-template and prepared-template cache.
//!
//! Entries are keyed by path (+ blur kernel / size / method). Hot lookups trust
//! cached entries without `stat`, so an edit on disk is seen only after
//! [`clear_search_cache`]. The cache is process-global for reuse within a
//! macro; call [`clear_search_cache`] when a run finishes so peak RSS can be
//! released (also clears Rayon FFT/direct TLS via
//! [`sqyre_match::clear_match_scratch`]).

use crate::image_util::{flip_image_buf, load_rgb_image};
use crate::VisionError;
use parking_lot::RwLock;
use sqyre_domain::{Mask, PlaneFlip};
use sqyre_match::MatchMethod;
use sqyre_match::{blur_image_owned, prepare_template, ImageBuf, PreparedTemplate};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::SystemTime;

/// Soft cap on cached template + prepared-template bytes (evict oldest on insert).
const MAX_CACHE_BYTES: usize = 64 * 1024 * 1024;

/// Monotonic "clock" used to stamp recency without a write lock: a hit stores
/// the next tick into the entry's atomic field via a shared reference, so
/// touching an entry never needs to upgrade the cache's read lock to a write
/// lock. Recency order is only consulted (via an O(n) scan) when evicting on
/// insert, which is far rarer than lookups.
fn next_tick() -> u64 {
    static CLOCK: AtomicU64 = AtomicU64::new(0);
    CLOCK.fetch_add(1, Ordering::Relaxed)
}

struct Entry<T> {
    value: Arc<T>,
    mod_time: SystemTime,
    bytes: usize,
    last_used: AtomicU64,
}

type Entries<T> = HashMap<String, Entry<T>>;

#[derive(Default)]
struct SearchCache {
    templates: Entries<ImageBuf>,
    /// Packed/sparse template samples for a (template, mask, method) triple:
    /// the work [`prepare_template`] would otherwise redo on every match
    /// attempt against the same icon.
    prepared: Entries<PreparedTemplate>,
    bytes: usize,
}

/// What the cache keeps, and which of its maps holds it.
trait Cached: Sized {
    fn entries(cache: &SearchCache) -> &Entries<Self>;
    fn entries_mut(cache: &mut SearchCache) -> &mut Entries<Self>;
    fn approx_bytes(&self) -> usize;
}

impl Cached for ImageBuf {
    fn entries(cache: &SearchCache) -> &Entries<Self> {
        &cache.templates
    }
    fn entries_mut(cache: &mut SearchCache) -> &mut Entries<Self> {
        &mut cache.templates
    }
    fn approx_bytes(&self) -> usize {
        self.data().len()
    }
}

impl Cached for PreparedTemplate {
    fn entries(cache: &SearchCache) -> &Entries<Self> {
        &cache.prepared
    }
    fn entries_mut(cache: &mut SearchCache) -> &mut Entries<Self> {
        &mut cache.prepared
    }
    fn approx_bytes(&self) -> usize {
        PreparedTemplate::approx_bytes(self)
    }
}

/// The least recently used of `entries`: when it was used, and its key.
fn oldest<T>(entries: &Entries<T>) -> Option<(u64, String)> {
    entries
        .iter()
        .map(|(key, entry)| (entry.last_used.load(Ordering::Relaxed), key))
        .min()
        .map(|(tick, key)| (tick, key.clone()))
}

/// Searches that run at the same time may each build an entry that is not kept
/// yet; every insert answers with the first one, so they share it. Nothing
/// waits for another's build: a build uses the Rayon pool, and a pool worker
/// that waits there can take up a second search needing the same entry, which
/// would wait for its own thread.
impl SearchCache {
    fn remove<T: Cached>(&mut self, key: &str) {
        if let Some(entry) = T::entries_mut(self).remove(key) {
            self.bytes = self.bytes.saturating_sub(entry.bytes);
        }
    }

    /// Drops the least recently used entries of both maps until `extra` more
    /// bytes fit.
    fn evict_until_fits(&mut self, extra: usize) {
        while self.bytes + extra > MAX_CACHE_BYTES {
            match (oldest(&self.templates), oldest(&self.prepared)) {
                (Some((template, key)), prepared)
                    if prepared.as_ref().is_none_or(|(tick, _)| template < *tick) =>
                {
                    self.remove::<ImageBuf>(&key);
                }
                (_, Some((_, key))) => self.remove::<PreparedTemplate>(&key),
                (_, None) => break,
            }
        }
    }

    fn insert<T: Cached>(&mut self, key: String, value: T, mod_time: SystemTime) -> Arc<T> {
        let held = T::entries(self).get(&key);
        if let Some(held) = held.filter(|held| held.mod_time == mod_time) {
            return Arc::clone(&held.value);
        }
        self.remove::<T>(&key);
        let bytes = value.approx_bytes();
        self.evict_until_fits(bytes);
        self.bytes += bytes;
        let value = Arc::new(value);
        let entry = Entry {
            value: Arc::clone(&value),
            mod_time,
            bytes,
            last_used: AtomicU64::new(next_tick()),
        };
        T::entries_mut(self).insert(key, entry);
        value
    }

    fn clear(&mut self) {
        self.templates.clear();
        self.prepared.clear();
        self.bytes = 0;
    }
}

fn cache() -> &'static RwLock<SearchCache> {
    static CACHE: OnceLock<RwLock<SearchCache>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(SearchCache::default()))
}

fn template_cache_key(path: &Path, blur_kernel: i32, plane_flip: PlaneFlip) -> String {
    format!("{}\0{blur_kernel}\0{plane_flip:?}", path.display())
}

/// Prepared-template cache key: template identity (path + blur + flip) is the same as
/// [`template_cache_key`]; the mask's settings and the match method also select
/// distinct packing, so an edited mask is never answered from the old one.
fn prepared_cache_key(
    icon_path: &Path,
    blur_kernel: i32,
    plane_flip: PlaneFlip,
    mask: Option<&Mask>,
    method: MatchMethod,
) -> String {
    format!(
        "{}\0{blur_kernel}\0{plane_flip:?}\0{method:?}\0{mask:?}",
        icon_path.display()
    )
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

/// Snapshot of process-global search-cache occupancy (for leak / RSS diagnostics).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SearchCacheStats {
    /// Approximate retained bytes across templates and prepared entries.
    pub bytes: usize,
    pub templates: usize,
    pub prepared: usize,
}

/// Current search-cache size (does not clear or mutate the cache).
pub fn search_cache_stats() -> SearchCacheStats {
    let guard = cache().read();
    SearchCacheStats {
        bytes: guard.bytes,
        templates: guard.templates.len(),
        prepared: guard.prepared.len(),
    }
}

/// Clears all cached and prepared templates (call after a macro finishes).
///
/// Also releases per-Rayon-worker FFT/direct match scratch so peak DFT buffers do not
/// keep process RSS ratcheted across runs.
pub fn clear_search_cache() {
    cache().write().clear();
    sqyre_match::clear_match_scratch();
}

/// Clears all cached templates (tests).
pub fn reset_search_cache_for_testing() {
    clear_search_cache();
}

/// Serializes tests that share the process-global search cache: every test
/// that searches for an icon takes it, or it adds entries while another counts.
pub fn with_search_cache_test_lock<R>(f: impl FnOnce() -> R) -> R {
    use parking_lot::Mutex;
    use std::sync::OnceLock;
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    let lock = LOCK.get_or_init(|| Mutex::new(()));
    let _guard = lock.lock();
    f()
}

/// The entry at `key`, else what `build` makes of the icon file, kept. An entry
/// is trusted without `stat`: an edit on disk is seen only after
/// [`clear_search_cache`].
fn get_or_build<T: Cached>(
    key: String,
    icon_path: &Path,
    build: impl FnOnce() -> Result<T, VisionError>,
) -> Result<Arc<T>, VisionError> {
    if let Some(entry) = T::entries(&cache().read()).get(&key) {
        // Stamp recency through the atomic field only: no write-lock upgrade needed.
        entry.last_used.store(next_tick(), Ordering::Relaxed);
        return Ok(Arc::clone(&entry.value));
    }
    let mod_time = file_mtime(icon_path).ok_or_else(|| VisionError::Missing {
        path: icon_path.to_path_buf(),
    })?;
    let value = build()?;
    let kept = cache().write().insert(key, value, mod_time);
    Ok(kept)
}

/// Load (or reuse) a blurred template for `icon_path` at `blur_kernel`, optionally
/// mirrored via `plane_flip` before blur.
pub fn get_cached_blurred_template(
    icon_path: &Path,
    blur_kernel: i32,
    plane_flip: PlaneFlip,
) -> Result<Arc<ImageBuf>, VisionError> {
    let key = template_cache_key(icon_path, blur_kernel, plane_flip);
    get_or_build(key, icon_path, || {
        let raw = load_rgb_image(icon_path)?;
        let oriented = flip_image_buf(&raw, plane_flip);
        blur_image_owned(oriented, blur_kernel).map_err(|source| VisionError::Blur {
            path: icon_path.to_path_buf(),
            source,
        })
    })
}

/// Load (or reuse) the packed/sparse template for `icon_path` at `blur_kernel`, for `method`,
/// masked by `mask` if any: its settings and the pixels it keeps of the template.
///
/// Caches `build_packed_template` + `SparseTemplate::from_packed` alongside the blurred
/// template cache, so repeated match attempts against the same icon (wait/repeat loops)
/// skip re-packing.
pub fn get_cached_prepared_template(
    icon_path: &Path,
    blur_kernel: i32,
    plane_flip: PlaneFlip,
    template: &ImageBuf,
    mask: Option<(&Mask, &[u8])>,
    method: MatchMethod,
) -> Result<Arc<PreparedTemplate>, VisionError> {
    let key = prepared_cache_key(
        icon_path,
        blur_kernel,
        plane_flip,
        mask.map(|(m, _)| m),
        method,
    );

    get_or_build(key, icon_path, || {
        prepare_template(template, mask.map(|(_, kept)| kept), method).map_err(|source| {
            VisionError::Prepare {
                path: icon_path.to_path_buf(),
                source,
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};
    use rayon::prelude::*;
    use sqyre_match::search_blur_kernel;

    fn write_rgb(path: &Path, w: u32, h: u32, fill: [u8; 3]) {
        let img = RgbImage::from_pixel(w, h, Rgb(fill));
        img.save(path).unwrap();
    }

    #[test]
    fn cache_hit_skips_stat_after_first_load() {
        with_search_cache_test_lock(|| {
            reset_search_cache_for_testing();
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("icon.png");
            write_rgb(&path, 8, 8, [10, 20, 30]);
            let k = search_blur_kernel(1);
            let a = get_cached_blurred_template(&path, k, PlaneFlip::None).unwrap();
            // Remove the file; a trusted hot hit must not re-stat / fail.
            std::fs::remove_file(&path).unwrap();
            let b = get_cached_blurred_template(&path, k, PlaneFlip::None).unwrap();
            assert!(Arc::ptr_eq(&a, &b));
        });
    }

    #[test]
    fn cache_hit_reuses_same_arc() {
        with_search_cache_test_lock(|| {
            reset_search_cache_for_testing();
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("icon.png");
            write_rgb(&path, 8, 8, [10, 20, 30]);
            let k = search_blur_kernel(1);
            let a = get_cached_blurred_template(&path, k, PlaneFlip::None).unwrap();
            let b = get_cached_blurred_template(&path, k, PlaneFlip::None).unwrap();
            assert!(Arc::ptr_eq(&a, &b));
        });
    }

    #[test]
    fn stats_track_bytes_and_clear() {
        with_search_cache_test_lock(|| {
            reset_search_cache_for_testing();
            assert_eq!(search_cache_stats(), SearchCacheStats::default());
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("icon.png");
            write_rgb(&path, 8, 8, [10, 20, 30]);
            let _ =
                get_cached_blurred_template(&path, search_blur_kernel(0), PlaneFlip::None).unwrap();
            let stats = search_cache_stats();
            assert_eq!(stats.templates, 1);
            assert!(stats.bytes > 0);
            clear_search_cache();
            assert_eq!(search_cache_stats(), SearchCacheStats::default());
        });
    }

    /// Post-macro cleanup contract: templates + prepared entries drop to zero.
    #[test]
    fn clear_search_cache_zeros_prepared_and_templates() {
        with_search_cache_test_lock(|| {
            reset_search_cache_for_testing();
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("icon.png");
            write_rgb(&path, 12, 12, [9, 8, 7]);
            let k = search_blur_kernel(0);
            let tmpl = get_cached_blurred_template(&path, k, PlaneFlip::None).unwrap();
            let _prepared = get_cached_prepared_template(
                &path,
                k,
                PlaneFlip::None,
                tmpl.as_ref(),
                None,
                MatchMethod::CcoeffNormed,
            )
            .unwrap();
            let before = search_cache_stats();
            assert_eq!(before.templates, 1);
            assert_eq!(before.prepared, 1);
            assert!(before.bytes > 0);

            clear_search_cache();
            assert_eq!(
                search_cache_stats(),
                SearchCacheStats::default(),
                "post-run clear must drop every search-cache retainer"
            );
        });
    }

    #[test]
    fn parallel_misses_share_one_template() {
        with_search_cache_test_lock(|| {
            reset_search_cache_for_testing();
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("icon.png");
            write_rgb(&path, 16, 16, [40, 50, 60]);
            let k = search_blur_kernel(1);
            let paths: Vec<_> = (0..8).map(|_| path.clone()).collect();
            let results: Vec<_> = paths
                .into_par_iter()
                .map(|p| get_cached_blurred_template(&p, k, PlaneFlip::None).unwrap())
                .collect();
            let first = &results[0];
            assert!(results.iter().all(|a| Arc::ptr_eq(a, first)));
        });
    }
}
