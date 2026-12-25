//! The Data Editor's two tools (`data-editor-forms.md`, Screen Cap and
//! Match Check): a picture of a search area, and what an item's icon
//! matches in one. They change nothing they list.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sqyre_domain::{
    kind, CoordRef, EntityId, EntityName, EntityRef, Item, MatchMethod, NameKey, Percent, PlaneFlip,
};
use sqyre_persist::{InProgram, Op, PicturedItem, PngImage};
use sqyre_ports::{
    capture_area, CaptureError, DesktopRect, Freshness, ImageBuf, RunCatalog, SearchError,
    SearchInput, SearchOutput,
};
use sqyre_ui::{ImageViewState, JobId, MatchCheckState, Path, Segment};

use crate::macros::capture::ScreenPick;
use crate::placement::{area_rect, PlaceCtx};
use crate::view::data::{DataSelection, DataTab};
use crate::view::PageKind;
use crate::SqyreApp;

/// The least time from one look at the screen to the next.
const LOOK_EVERY: Duration = Duration::from_millis(200);

/// What Match Check matches with: an Image Search's own settings, kept
/// only while Sqyre runs.
#[derive(Debug, Clone, PartialEq, sqyre_domain::Fields)]
pub struct MatchSettings {
    /// How closely the screen must match an item to count.
    #[field(kind = Bounded(Bounded::MATCH_TOLERANCE))]
    pub tolerance: f64,
    /// How much the screen and items are blurred before matching.
    #[field(kind = Bounded(Bounded::BLUR))]
    pub blur: i32,
    /// How much of the search crop's resolution is used for matching.
    #[field(label = "Match scale", kind = Bounded(Bounded::MATCH_SCALE_PERCENT))]
    pub match_scale_percent: Percent<i32>,
    /// The comparison used to score a match.
    #[field(label = "Method")]
    pub match_method: MatchMethod,
    /// Mirror the items before matching.
    pub plane_flip: PlaneFlip,
}

impl sqyre_domain::Unused for MatchSettings {}

impl Default for MatchSettings {
    fn default() -> Self {
        Self {
            tolerance: 0.95,
            blur: 0,
            match_scale_percent: Percent(100),
            match_method: MatchMethod::default(),
            plane_flip: PlaneFlip::default(),
        }
    }
}

/// Why a tool has no picture to show.
#[derive(Debug, Clone, thiserror::Error)]
enum ToolError {
    #[error("the search area has a variable for an edge, so its place is not known here")]
    Unplaced,
    #[error("the item has no icon to look for")]
    NoIcon,
    #[error(transparent)]
    Capture(#[from] CaptureError),
    #[error(transparent)]
    Search(#[from] SearchError),
    #[error("could not write the picture: {0}")]
    Encode(Arc<image::ImageError>),
}

/// A search area's picture.
pub(crate) struct Shot {
    area: EntityId<kind::SearchArea>,
    pub(crate) png: Arc<[u8]>,
}

#[derive(Default)]
pub struct ScreenCap {
    /// What the picture is saved as, and a new item called.
    pub(crate) name: String,
    pub(crate) shot: Option<Shot>,
    pub(crate) zoom: ImageViewState,
    /// What the last take or save came to.
    pub(crate) said: String,
    taking: Option<(EntityId<kind::SearchArea>, JobId)>,
    saving: Option<JobId>,
}

/// What one check is of. The same again gives the same on one picture.
#[derive(Clone, PartialEq)]
struct Asked {
    item: EntityId<kind::Item>,
    variant: EntityId<kind::Variant>,
    area: String,
    settings: MatchSettings,
}

/// A finished check, with the picture it was of.
pub(crate) struct Checked {
    asked: Asked,
    pub(crate) region: ImageBuf,
    pub(crate) output: SearchOutput,
}

impl Checked {
    pub(crate) fn settings(&self) -> &MatchSettings {
        &self.asked.settings
    }
}

#[derive(Default)]
pub struct MatchCheck {
    pub(crate) settings: MatchSettings,
    /// The search area looked in, as a reference.
    pub(crate) area: String,
    /// The picture stands still; settings are still checked on it.
    pub(crate) paused: bool,
    pub(crate) zoom: ImageViewState,
    pub(crate) state: MatchCheckState,
    pub(crate) checked: Option<Checked>,
    pub(crate) error: Option<String>,
    /// What failed, not to be tried again until it is asked for.
    failed: Option<Asked>,
    running: Option<(Asked, JobId)>,
    looked: Option<Instant>,
}

type CheckResult = Result<(ImageBuf, SearchOutput), ToolError>;

fn encode_png(image: &ImageBuf) -> Result<Arc<[u8]>, ToolError> {
    use image::ImageEncoder as _;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            image.rgb(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|error| ToolError::Encode(Arc::new(error)))?;
    Ok(png.into())
}

/// The search area a reference's text names.
fn area_named(wire: &str) -> Option<EntityRef<kind::SearchArea>> {
    match CoordRef::<kind::SearchArea>::parse(wire) {
        CoordRef::Entity(target) => Some(target.area),
        _ => None,
    }
}

/// Where Screen Cap's buttons and problems are.
pub fn screen_cap_path() -> Path {
    Path::named("screen-cap")
}

/// Where Match Check's buttons are.
pub fn match_check_path() -> Path {
    Path::named("match-check")
}

impl SqyreApp {
    fn tool_shows(&self, tab: DataTab) -> bool {
        self.page == PageKind::Data && self.data_tab == tab && self.running_macro.is_none()
    }

    /// Start what the showing tool needs. Called as it is drawn, so a
    /// window nobody can see looks at nothing.
    pub(crate) fn run_tools(&mut self) {
        if self.tool_shows(DataTab::ScreenCap) {
            let Some(DataSelection::SearchArea(area)) = self.selected_data else {
                return;
            };
            let have = self.screen_cap.shot.as_ref().map(|shot| shot.area);
            if have != Some(area) && self.screen_cap.said.is_empty() {
                self.take_shot();
            }
        } else if self.tool_shows(DataTab::MatchCheck) {
            self.check_match();
        }
    }

    /// Another entity or tab was selected: what a tool said was of the last.
    pub(crate) fn reset_tools(&mut self) {
        self.screen_cap.said.clear();
        self.screen_cap.shot = None;
        self.match_check.error = None;
        self.match_check.failed = None;
    }

    fn area_of(
        &self,
        id: EntityId<kind::SearchArea>,
    ) -> Option<(EntityName<kind::SearchArea>, EntityRef<kind::SearchArea>)> {
        let (program_name, program) = self
            .core
            .library
            .handle
            .library()
            .programs()
            .by_id(self.selected_program?)?;
        let name = program
            .coordinates
            .values()
            .find_map(|coordinates| coordinates.search_areas.by_id(id))
            .map(|(name, _)| name.clone())?;
        let area = EntityRef::new(program_name.as_str(), name.as_str());
        Some((name, area))
    }

    /// Take the selected search area's picture.
    pub(crate) fn take_shot(&mut self) {
        let Some(DataSelection::SearchArea(id)) = self.selected_data else {
            return;
        };
        if self.screen_cap.taking.is_some() {
            return;
        }
        let Some((name, area)) = self.area_of(id) else {
            return;
        };
        if self.screen_cap.name.trim().is_empty() {
            self.screen_cap.name = name.as_str().to_string();
        }
        self.screen_cap.said.clear();
        let Some(rect) = self.search_area_rect(&area) else {
            self.screen_cap.said = ToolError::Unplaced.to_string();
            return;
        };
        let capturer = self.core.platform.adapters.capturer.clone();
        let job = self.core.platform.jobs.spawn(move || {
            let taken = capture_area(&*capturer, rect, Freshness::Fresh)?;
            encode_png(&taken.image)
        });
        self.screen_cap.taking = Some((id, job));
    }

    /// Pick two corners on the screen: a Temporary search area, selected
    /// and so taken.
    pub(crate) fn pick_shot_area(&mut self) {
        if self.screen_pick.is_some() || !self.gate().may_change() {
            return;
        }
        self.core.platform.bridges.chords.suspend();
        let target = sqyre_bridges::ClickTarget::Area;
        self.core.platform.bridges.screen_click.arm(target);
        self.screen_pick = Some(ScreenPick {
            action: None,
            segments: Vec::new(),
            path: screen_cap_path(),
        });
    }

    /// Select the search area `wire` names, in Screen Cap.
    pub(crate) fn select_shot_area(&mut self, wire: &str) {
        let Some(area) = area_named(wire) else {
            return;
        };
        self.refresh_if_changed();
        let library = self.core.library.handle.library();
        let found = library
            .programs()
            .id(area.program.key())
            .and_then(|program| {
                let (_, held) = library.programs().by_id(program)?;
                let area = held
                    .coordinates
                    .values()
                    .find_map(|coordinates| coordinates.search_areas.id(area.name.key()))?;
                Some(DataSelection::SearchArea(area).path(program))
            });
        if let Some(path) = found {
            self.show_page(PageKind::Data);
            self.select(&DataTab::ScreenCap.path());
            self.select(&path);
        }
    }

    /// Save the picture as a file, beside the rest of the data.
    pub(crate) fn save_shot(&mut self) {
        let (Some(shot), None) = (&self.screen_cap.shot, self.screen_cap.saving) else {
            return;
        };
        let (data, name) = (self.core.library.data_dir.clone(), self.shot_name());
        let png = shot.png.clone();
        self.screen_cap.saving = Some(
            self.core
                .platform
                .jobs
                .spawn(move || data.save_screen_cap(&name, &png, std::time::SystemTime::now())),
        );
    }

    pub(crate) fn reveal_shots(&mut self) {
        let folder = self.core.library.data_dir.screen_caps();
        if let Err(error) = std::fs::create_dir_all(&folder) {
            self.core.report.error(screen_cap_path(), error.to_string());
            return;
        }
        self.reveal(&folder, screen_cap_path());
    }

    fn shot_name(&self) -> String {
        match self.screen_cap.name.trim() {
            "" => "Screen Cap".to_string(),
            name => name.to_string(),
        }
    }

    /// Make an item of the picture: its Original icon, in one step.
    pub(crate) fn item_from_shot(&mut self) {
        let library = self.core.library.handle.library();
        let program = self.selected_program.and_then(|id| library.target(id));
        let (Some(shot), Some(program)) = (&self.screen_cap.shot, program) else {
            return;
        };
        if !self.gate().may_change() {
            return;
        }
        let place = InProgram::<kind::Item> {
            program,
            at: (),
            name: EntityName::new(self.shot_name()),
        };
        let made = PicturedItem {
            item: Item::default(),
            original: PngImage::png(shot.png.clone()),
        };
        let names = |app: &Self| -> Vec<String> {
            let library = app.core.library.handle.library();
            let program = app
                .selected_program
                .and_then(|id| library.programs().by_id(id));
            let items = program.map(|(_, program)| program.items.entries());
            let items = items.into_iter().flatten();
            items
                .map(|(_, name, _)| name.as_str().to_string())
                .collect()
        };
        let before = names(self);
        if self
            .core
            .commit(vec![Op::create(place, made)], &screen_cap_path())
        {
            // A taken name got a counter.
            if let Some(name) = names(self).iter().find(|name| !before.contains(name)) {
                self.screen_cap.said = format!("Made the item {name}");
            }
        }
    }

    /// Take what the tools' jobs finished.
    pub(crate) fn poll_tools(&mut self) {
        let jobs = self.core.platform.jobs.clone();
        if let Some((area, job)) = self.screen_cap.taking.filter(|(_, job)| jobs.is_done(*job)) {
            self.screen_cap.taking = None;
            let cap = &mut self.screen_cap;
            // Another area may have been selected since.
            if self.selected_data == Some(DataSelection::SearchArea(area)) {
                match jobs.drain::<Result<Arc<[u8]>, ToolError>>(job) {
                    Some(Ok(png)) => cap.shot = Some(Shot { area, png }),
                    Some(Err(error)) => cap.said = error.to_string(),
                    None => cap.said = "Taking the picture failed".into(),
                }
            } else {
                jobs.drain::<Result<Arc<[u8]>, ToolError>>(job);
            }
        }
        if let Some(job) = self.screen_cap.saving.filter(|job| jobs.is_done(*job)) {
            self.screen_cap.saving = None;
            self.screen_cap.said = match jobs.drain::<sqyre_persist::Result<PathBuf>>(job) {
                Some(Ok(path)) => format!("Saved {}", path.display()),
                Some(Err(error)) => format!("Could not save the picture: {error}"),
                None => "Saving the picture failed".into(),
            };
        }
        self.poll_match();
    }

    fn poll_match(&mut self) {
        let jobs = self.core.platform.jobs.clone();
        let check = &mut self.match_check;
        let Some((asked, job)) = check.running.take_if(|(_, job)| jobs.is_done(*job)) else {
            return;
        };
        match jobs.drain::<CheckResult>(job) {
            Some(Ok((region, output))) => {
                check.error = None;
                check.failed = None;
                check.checked = Some(Checked {
                    asked,
                    region,
                    output,
                });
                check.state.invalidate();
            }
            failed => {
                check.error = Some(match failed {
                    Some(Err(error)) => error.to_string(),
                    _ => "The check failed".to_string(),
                });
                // Not again by itself: the desktop may ask each time.
                check.failed = Some(asked);
            }
        }
    }

    /// Match again: go on looking at the screen, and try what failed.
    pub(crate) fn resume_match(&mut self) {
        self.match_check.paused = false;
        self.match_check.failed = None;
    }

    /// Look again, unless nothing would come of it: a paused picture is
    /// matched again only with something new.
    fn check_match(&mut self) {
        let (Some(DataSelection::Item(item)), Some(variant)) =
            (self.selected_data, self.selected_variant)
        else {
            self.match_check.checked = None;
            return;
        };
        let check = &self.match_check;
        if check.running.is_some() || check.area.is_empty() {
            return;
        }
        let asked = Asked {
            item,
            variant,
            area: check.area.clone(),
            settings: check.settings.clone(),
        };
        if check.failed.as_ref() == Some(&asked) {
            return;
        }
        let last = check.checked.as_ref().filter(|_| check.paused);
        let frozen = last.filter(|last| last.asked.area == asked.area);
        if frozen.is_some_and(|last| last.asked == asked) {
            return;
        }
        let frozen = frozen.map(|last| last.region.clone());
        let started = self.start_match(&asked, frozen);
        let check = &mut self.match_check;
        let other = |last: &Checked| last.asked.item != item || last.asked.variant != variant;
        if check.checked.as_ref().is_some_and(other) {
            check.checked = None;
        }
        match started {
            Ok(job) => check.running = Some((asked, job)),
            Err(error) => {
                check.error = Some(error.to_string());
                check.failed = Some(asked);
            }
        }
    }

    fn start_match(&mut self, asked: &Asked, frozen: Option<ImageBuf>) -> Result<JobId, ToolError> {
        let library = self.core.library.handle.library();
        let program = self
            .selected_program
            .and_then(|id| library.programs().by_id(id));
        let found = program.and_then(|(name, program)| {
            let (item_name, item) = program.items.by_id(asked.item)?;
            let at = library
                .variants(asked.item)?
                .entries()
                .position(|(id, _, ())| id == asked.variant)?;
            let catalog = &self.core.library.catalog;
            let icon = catalog
                .variant_files(name.key(), item_name.key())
                .into_iter()
                .nth(at)?;
            let mask = (!item.mask.is_empty())
                .then(|| catalog.mask_file(name.key(), &NameKey::of(item.mask.as_str())))
                .flatten();
            Some((icon, mask))
        });
        let (icon, mask) = found.ok_or(ToolError::NoIcon)?;
        let rect = area_named(&asked.area)
            .and_then(|area| self.search_area_rect(&area))
            .ok_or(ToolError::Unplaced)?;
        let now = Instant::now();
        let wait = match (&frozen, self.match_check.looked) {
            (None, Some(last)) => LOOK_EVERY.saturating_sub(now - last),
            _ => Duration::ZERO,
        };
        self.match_check.looked = Some(now + wait);
        let capturer = self.core.platform.adapters.capturer.clone();
        let templates = self.core.platform.adapters.templates.clone();
        let settings = asked.settings.clone();
        let close_distance = self
            .core
            .settings
            .value
            .runtime
            .run_options()
            .close_match_distance;
        Ok(self.core.platform.jobs.spawn(move || -> CheckResult {
            std::thread::sleep(wait);
            let region = match frozen {
                Some(region) => region,
                None => capture_area(&*capturer, rect, Freshness::Latest)?.image,
            };
            let output = templates.search(&SearchInput {
                region: &region,
                template: &icon,
                mask: mask.as_deref(),
                blur: u32::try_from(settings.blur).unwrap_or(0),
                flip: settings.plane_flip,
                method: settings.match_method,
                scale: Percent(u32::try_from(settings.match_scale_percent.0).unwrap_or(100)),
                threshold: settings.tolerance,
                close_distance,
            })?;
            Ok((region, output))
        }))
    }

    /// Where a search area is on the desktop now.
    fn search_area_rect(&self, area: &EntityRef<kind::SearchArea>) -> Option<DesktopRect> {
        area_rect(
            self.core.library.handle.library(),
            area,
            &PlaceCtx::now(&self.core),
        )
    }

    /// Whether `path` is a tool's button, done here.
    pub(crate) fn tool_edited(&mut self, path: &Path) -> bool {
        let field = match path.segments() {
            [Segment::Named("screen-cap" | "match-check"), Segment::Field(field)] => *field,
            _ => return false,
        };
        match field {
            "take" => self.take_shot(),
            "pick" => self.pick_shot_area(),
            "save" => self.save_shot(),
            "folder" => self.reveal_shots(),
            "new-item" => self.item_from_shot(),
            "pause" => self.match_check.paused = true,
            "resume" => self.resume_match(),
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests;
