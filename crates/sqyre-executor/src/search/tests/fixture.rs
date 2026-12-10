//! [`SearchFixture`]: one Image Search run against a fake capture, with its
//! templates on disk and the recording doubles, under the search-cache lock.

use super::{capturer_frames, capturer_next, MapIcons};
use crate::backends::ItemMeta;
use crate::run::{execute_macro_with, ExecDeps};
use crate::test_support::{fast_macro_of, FixedResolver, RecordingBackend, RecordingCapturer};
use crate::{lines_for, ActionLogEntry, SharedActionLog};
use ::image::RgbaImage;
use sqyre_domain::{Action, ActionId, ActionKind, CoordinateRef, ImageSearchData, Macro};
use sqyre_ports::AutomationBackend;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

/// An Image Search action on `Prog~Box` with `data`'s other fields.
pub(super) fn image_search(data: ImageSearchData) -> Action {
    Action::new(ActionKind::ImageSearch(Box::new(data)))
}

/// [`ImageSearchData`] for `targets` at `tolerance`, named "find" on `Prog~Box`.
pub(super) fn search_data(targets: &[&str], tolerance: f64) -> ImageSearchData {
    ImageSearchData {
        name: "find".into(),
        targets: targets.iter().map(|t| (*t).into()).collect(),
        search_area: CoordinateRef("Prog~Box".into()),
        tolerance,
        ..Default::default()
    }
}

pub(super) struct SearchFixture {
    dir: tempfile::TempDir,
    icons: MapIcons,
    capturer: RecordingCapturer,
    resolver: FixedResolver,
    close_matches: Option<i32>,
    variant_exit_early: Option<bool>,
}

/// What one [`SearchFixture`] run left behind.
pub(super) struct SearchRun {
    pub backend: RecordingBackend,
    pub capturer: RecordingCapturer,
    pub logger: SharedActionLog,
    pub macro_: Macro,
    /// The first root action's id (the search under test).
    pub id: ActionId,
}

impl SearchRun {
    pub fn entries(&self) -> Vec<ActionLogEntry> {
        self.logger.entries_for(self.id)
    }

    pub fn lines(&self) -> Vec<String> {
        lines_for(&self.entries())
    }

    pub fn var(&self, name: &str) -> Option<String> {
        self.macro_.variables.get(name).map(|v| v.as_display())
    }

    /// Steps and finds of the first item pipeline card the search logged.
    pub fn pipeline(&self) -> (Vec<sqyre_ports::LogImage>, Vec<sqyre_ports::LogFind>) {
        self.entries()
            .into_iter()
            .find_map(|e| match e {
                ActionLogEntry::ItemPipeline { steps, finds, .. } => Some((steps, finds)),
                _ => None,
            })
            .expect("pipeline logged")
    }
}

impl SearchFixture {
    /// Every capture returns `capture`.
    pub fn new(capture: RgbaImage) -> Self {
        Self::with_capturer(capturer_next(capture))
    }

    /// Captures return `queue` in order, then `next`.
    pub fn frames(queue: Vec<RgbaImage>, next: Option<RgbaImage>) -> Self {
        Self::with_capturer(capturer_frames(queue, next))
    }

    fn with_capturer(capturer: RecordingCapturer) -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            icons: MapIcons {
                paths: HashMap::new(),
                masks: HashMap::new(),
                meta: HashMap::new(),
            },
            capturer,
            resolver: crate::test_support::SEARCH_FIXED_AREA,
            close_matches: None,
            variant_exit_early: None,
        }
    }

    fn save(&self, file: &str, img: &RgbaImage) -> PathBuf {
        let path = self.dir.path().join(file);
        img.save(&path).unwrap();
        path
    }

    /// Catalog item `key` with one template variant per image, saved under
    /// the catalog file convention: `Item.png`, then `Item~1.png`, ….
    pub fn item(mut self, key: &str, variants: &[&RgbaImage], meta: Option<ItemMeta>) -> Self {
        let paths = variants
            .iter()
            .enumerate()
            .map(|(i, img)| match i {
                0 => self.save_variant(key, None, img),
                _ => self.save_variant(key, Some(&i.to_string()), img),
            })
            .collect();
        self.icons.paths.insert(key.into(), paths);
        if let Some(meta) = meta {
            self.icons.meta.insert(key.into(), meta);
        }
        self
    }

    /// Named variant `name` of item `key` (`Item~name.png`), after its others.
    pub fn variant(mut self, key: &str, name: &str, img: &RgbaImage) -> Self {
        let path = self.save_variant(key, Some(name), img);
        self.icons.paths.entry(key.into()).or_default().push(path);
        self
    }

    /// `img` saved as `key`'s variant file, in a folder of its own per item.
    fn save_variant(&self, key: &str, name: Option<&str>, img: &RgbaImage) -> PathBuf {
        let item = key.rsplit('~').next().unwrap_or(key);
        let folder = key.replace('~', "_");
        std::fs::create_dir_all(self.dir.path().join(&folder)).unwrap();
        let stem = match name {
            Some(name) => format!("{item}~{name}"),
            None => item.to_string(),
        };
        self.save(&format!("{folder}/{stem}.png"), img)
    }

    /// Mask image for item `key`.
    pub fn mask(mut self, key: &str, mask: &RgbaImage) -> Self {
        let path = self.save(&format!("mask{}.png", self.icons.masks.len()), mask);
        self.icons.masks.insert(key.into(), path);
        self
    }

    pub fn resolver(mut self, resolver: FixedResolver) -> Self {
        self.resolver = resolver;
        self
    }

    pub fn close_matches(mut self, distance: i32) -> Self {
        self.close_matches = Some(distance);
        self
    }

    pub fn variant_exit_early(mut self, on: bool) -> Self {
        self.variant_exit_early = Some(on);
        self
    }

    /// Run `root` as a fast macro with a recording backend.
    pub fn run(self, root: Vec<Action>) -> SearchRun {
        let mut backend = RecordingBackend::default();
        let (capturer, logger, macro_, id) = self.run_on(&mut backend, root, None);
        SearchRun {
            backend,
            capturer,
            logger,
            macro_,
            id,
        }
    }

    /// Run `root` on `backend`, stopping when `stop` is set.
    pub fn run_on(
        mut self,
        backend: &mut dyn AutomationBackend,
        root: Vec<Action>,
        stop: Option<&AtomicBool>,
    ) -> (RecordingCapturer, SharedActionLog, Macro, ActionId) {
        let id = root.first().expect("a root action").id;
        let mut macro_ = fast_macro_of(root);
        let logger = SharedActionLog::new();
        sqyre_vision::with_search_cache_test_lock(|| {
            sqyre_vision::reset_search_cache_for_testing();
            let mut deps = ExecDeps::new(backend)
                .capturer(&mut self.capturer)
                .resolver(&self.resolver)
                .icons(&self.icons)
                .logger(&logger);
            if let Some(d) = self.close_matches {
                deps = deps.close_matches_distance(d);
            }
            if let Some(on) = self.variant_exit_early {
                deps = deps.variant_exit_early(on);
            }
            if let Some(stop) = stop {
                deps = deps.stop_flag(stop);
            }
            execute_macro_with(&mut macro_, deps).unwrap();
        });
        (self.capturer, logger, macro_, id)
    }
}
